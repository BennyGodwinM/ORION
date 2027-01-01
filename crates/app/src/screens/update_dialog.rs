//! Check for updates (VER-22, VER-23, VER-24). A check runs only when the user asks for one, at
//! the source chosen in Settings > All settings > Updates. An offered release shows its notes;
//! nothing is installed until the user chooses **Install update**, and installing never stops a
//! solver run (it replaces ORION's files; the new version starts at the next launch).

use crate::app_settings::{Values, UPDATE_CHANNEL, UPDATE_LOCATION, UPDATE_SOURCE};
use crate::update_http::HttpFetcher;
use crate::widgets::modal::{self, ModalFocus};
use crate::widgets::tool_button::{self, Icon};
use release_update::source::{self, Candidate, Channel, CheckResult, Source};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

pub const TITLE: ui_text::Text = ui_text::text!("update_dialog.title");
pub const INSTALL_LABEL: ui_text::Text = ui_text::text!("update_dialog.install_label");
pub const NOT_NOW_LABEL: ui_text::Text = ui_text::text!("update_dialog.not_now_label");
pub const CLOSE_LABEL: ui_text::Text = ui_text::text!("update_dialog.close_label");
pub const CANCEL_LABEL: ui_text::Text = ui_text::text!("update_dialog.cancel_label");
pub const SETTINGS_LABEL: ui_text::Text = ui_text::text!("update_dialog.settings_label");
pub const NOTES_HEADING: ui_text::Text = ui_text::text!("update_dialog.notes_heading");
pub const NO_SOURCE_TEXT: ui_text::Text = ui_text::text!("update_dialog.no_source_text");
pub const CHECKING_TEXT: ui_text::Text = ui_text::text!("update_dialog.checking_text");
pub const INSTALLING_TEXT: ui_text::Text = ui_text::text!("update_dialog.installing_text");
pub const RUN_ACTIVE_WARNING: ui_text::Text = ui_text::text!("update_dialog.run_active_warning");
const NO_KEY_TEXT: ui_text::Text = ui_text::text!("update_dialog.no_key_text");
const NO_LOCATION_TEXT: ui_text::Text = ui_text::text!("update_dialog.no_location_text");

/// The public key updates must be signed with, built in by the release pipeline.
const BUILT_IN_KEY: Option<&str> = option_env!("ORION_UPDATE_PUBLIC_KEY");

#[derive(Debug)]
enum View {
    NoSource,
    Checking,
    UpToDate { ignored: usize },
    Offer(Box<Candidate>),
    Installing,
    Installed(String),
    Failed(String),
}

enum Reply {
    Checked(Result<CheckResult, String>),
    Installed(Result<String, String>),
}

/// Where and what an install replaces.
#[derive(Clone, Debug)]
pub struct Target {
    pub public_key: String,
    pub installed_version: String,
    /// The running program; its folder is the install folder.
    pub program: Option<PathBuf>,
    /// The app-data folder (network policy, access log, downloads).
    pub app_dir: Option<PathBuf>,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            public_key: BUILT_IN_KEY.unwrap_or_default().trim().to_string(),
            installed_version: env!("CARGO_PKG_VERSION").to_string(),
            program: std::env::current_exe().ok(),
            app_dir: None,
        }
    }
}

#[derive(Default)]
pub struct UpdateDialog {
    pub open: bool,
    pub target: Target,
    view: Option<View>,
    reply: Option<Receiver<Reply>>,
    cancel: Arc<AtomicBool>,
    needs_initial_focus: bool,
    modal_focus: ModalFocus,
    return_focus: Option<egui::Id>,
}

/// The source the settings name; `Err` when a source is chosen with no location.
pub fn source_of(settings: &Values) -> Result<Source, String> {
    let location = settings.get(UPDATE_LOCATION).trim();
    let chosen = settings.get(UPDATE_SOURCE);
    if chosen == "None" {
        Ok(Source::None)
    } else if location.is_empty() {
        Err(NO_LOCATION_TEXT.to_string())
    } else if chosen == "URL" {
        Ok(Source::Url(location.to_string()))
    } else {
        Ok(Source::Folder(PathBuf::from(location)))
    }
}

fn install(candidate: &Candidate, target: &Target, cancel: &AtomicBool) -> Result<String, String> {
    let program = target.program.as_deref();
    let folder = program
        .and_then(Path::parent)
        .ok_or(ui_text::tr!("update_dialog.orion_could_not_find_its_own"))?;
    let staging = target
        .app_dir
        .clone()
        .unwrap_or_else(std::env::temp_dir)
        .join("update-download");
    let fetcher = HttpFetcher {
        app_dir: target.app_dir.clone(),
    };
    let package =
        source::package_folder(candidate, &staging, &fetcher).map_err(|e| e.to_string())?;
    if cancel.load(Ordering::SeqCst) {
        return Err(
            ui_text::tr!("update_dialog.the_install_was_cancelled_nothing_was").to_string(),
        );
    }
    // Check everything before the running program is touched.
    release_update::verify_package(&package, &target.public_key).map_err(|e| e.to_string())?;
    if let Some(program) = program.filter(|p| p.is_file()) {
        release_update::free_running_program(program)
            .map_err(|e| ui_text::tr!("update_dialog.orion_s_program_file_could_not", e = e))?;
    }
    let applied = release_update::apply_update(
        &package,
        folder,
        &target.installed_version,
        &target.public_key,
    )
    .map_err(|e| e.to_string())?;
    if package == staging {
        let _ = std::fs::remove_dir_all(&staging);
    }
    Ok(applied.to_version)
}

impl UpdateDialog {
    /// Opens the dialog and runs one check with the settings in force.
    pub fn check(&mut self, settings: &Values, ctx: &egui::Context, invoker: Option<egui::Id>) {
        self.open = true;
        self.needs_initial_focus = true;
        self.return_focus = invoker;
        self.reply = None;
        let source = match source_of(settings) {
            Ok(Source::None) => return self.view = Some(View::NoSource),
            Ok(source) => source,
            Err(problem) => return self.view = Some(View::Failed(problem)),
        };
        if self.target.public_key.is_empty() {
            return self.view = Some(View::Failed(NO_KEY_TEXT.to_string()));
        }
        let channel = if settings.get(UPDATE_CHANNEL) == "Preview" {
            Channel::Preview
        } else {
            Channel::Stable
        };
        let target = self.target.clone();
        self.view = Some(View::Checking);
        self.spawn(ctx, move || {
            let fetcher = HttpFetcher {
                app_dir: target.app_dir.clone(),
            };
            Reply::Checked(
                source::check(
                    &source,
                    channel,
                    &target.installed_version,
                    &target.public_key,
                    &fetcher,
                )
                .map_err(|e| e.to_string()),
            )
        });
    }

    fn spawn(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Reply + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        self.reply = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.reply else { return };
        let reply = match rx.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Reply::Checked(Err(ui_text::tr!(
                "update_dialog.the_update_check_stopped_unexpectedly"
            )
            .to_string())),
        };
        self.reply = None;
        self.needs_initial_focus = true;
        self.view = Some(match reply {
            Reply::Checked(Ok(found)) => match found.offer {
                Some(offer) => View::Offer(Box::new(offer)),
                None => View::UpToDate {
                    ignored: found.ignored,
                },
            },
            Reply::Installed(Ok(version)) => View::Installed(version),
            Reply::Checked(Err(e)) | Reply::Installed(Err(e)) => View::Failed(e),
        });
    }

    /// Whether a check or install is still running.
    pub fn busy(&self) -> bool {
        self.reply.is_some()
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        self.reply = None;
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(id) = self.return_focus.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    pub fn filter_modal_input(&mut self, raw_input: &mut egui::RawInput) {
        if self.open {
            self.modal_focus.filter_input(raw_input);
        }
    }

    /// Draws the dialog. Returns true when the user asked for the update settings.
    pub fn render(&mut self, ctx: &egui::Context, run_active: bool) -> bool {
        if !self.open {
            return false;
        }
        self.poll();
        let Some(view) = &self.view else {
            return false;
        };
        let mut order: Vec<egui::Id> = Vec::new();
        let mut close = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let (mut settings, mut confirmed) = (false, false);
        let focus = self.needs_initial_focus;
        let installed = &self.target.installed_version;
        modal::backdrop(ctx, "update_backdrop");
        modal::dialog_window(TITLE.get()).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading(TITLE);
            match view {
                View::NoSource => {
                    ui.add(egui::Label::new(NO_SOURCE_TEXT).wrap());
                }
                View::Checking | View::Installing => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if matches!(view, View::Checking) {
                            CHECKING_TEXT
                        } else {
                            INSTALLING_TEXT
                        });
                    });
                }
                View::UpToDate { ignored } => {
                    ui.label(ui_text::tr!(
                        "update_dialog.no_newer_update_was_found_you",
                        installed = installed
                    ));
                    if *ignored > 0 {
                        ui.add(
                            egui::Label::new(ui_text::tr!(
                                "update_dialog.release_s_at_the_source_were",
                                ignored = ignored
                            ))
                            .wrap(),
                        );
                    }
                }
                View::Offer(offer) => {
                    ui.label(ui_text::tr!(
                        "update_dialog.orion_v_is_available_you_have",
                        version = offer.manifest.version,
                        installed = installed
                    ));
                    ui.strong(NOTES_HEADING);
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(&offer.manifest.release_notes).wrap());
                        });
                    if run_active {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(RUN_ACTIVE_WARNING)
                                    .color(ui.visuals().warn_fg_color),
                            )
                            .wrap(),
                        );
                    }
                }
                View::Installed(version) => {
                    ui.add(
                        egui::Label::new(ui_text::tr!(
                            "update_dialog.orion_v_is_installed_close_orion",
                            version = version
                        ))
                        .wrap(),
                    );
                }
                View::Failed(problem) => {
                    ui.add(egui::Label::new(problem).wrap());
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                // The safe choice comes first and holds the focus when the dialog opens.
                let safe = ui
                    .button(match view {
                        View::Offer(_) => NOT_NOW_LABEL,
                        View::Checking | View::Installing => CANCEL_LABEL,
                        _ => CLOSE_LABEL,
                    })
                    .on_hover_text(ui_text::tr!(
                        "update_dialog.leave_the_installed_version_as_it"
                    ));
                order.push(safe.id);
                if focus {
                    safe.request_focus();
                }
                close |= safe.clicked();
                match view {
                    View::Offer(_) => {
                        let install = ui.button(INSTALL_LABEL).on_hover_text(ui_text::tr!(
                            "update_dialog.install_the_new_version_over_this"
                        ));
                        order.push(install.id);
                        confirmed = install.clicked();
                    }
                    View::NoSource | View::Failed(_) => {
                        let open =
                            tool_button::action_button(ui, Icon::Settings, SETTINGS_LABEL.get())
                                .on_hover_text(ui_text::tr!(
                                    "update_dialog.choose_where_orion_looks_for_updates"
                                ));
                        order.push(open.id);
                        settings = open.clicked();
                    }
                    _ => {}
                }
            });
        });
        self.needs_initial_focus = false;
        self.modal_focus.cycle(ctx, &order);
        if confirmed {
            if let Some(View::Offer(offer)) = self.view.replace(View::Installing) {
                self.cancel = Arc::default();
                let (target, cancel) = (self.target.clone(), Arc::clone(&self.cancel));
                self.needs_initial_focus = true;
                self.spawn(ctx, move || {
                    Reply::Installed(install(&offer, &target, &cancel))
                });
            }
        } else if close || settings {
            self.close(ctx);
        }
        settings
    }
}

/// VER-22 / VER-23: the update dialog driven through egui, as a user sees it.
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use release_update::{generate_keypair, write_signed_manifest};

    pub(crate) const NOTES: &str = "Fixed the mesh panel. Faster startup.";

    /// An install folder with v0.1.0 and an update folder holding a signed v0.2.0.
    pub(crate) struct Fixture {
        pub dir: tempfile::TempDir,
        pub public: String,
        pub settings: Values,
    }

    impl Fixture {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (secret, public) = generate_keypair();
            let (package, install) = (dir.path().join("updates"), dir.path().join("install"));
            std::fs::create_dir_all(&package).unwrap();
            std::fs::create_dir_all(&install).unwrap();
            std::fs::write(package.join("orion.exe"), "new").unwrap();
            std::fs::write(install.join("orion.exe"), "old").unwrap();
            write_signed_manifest(&package, "0.2.0", NOTES, &secret).unwrap();
            let mut settings = Values::default();
            settings.set(UPDATE_SOURCE, "Local folder").unwrap();
            settings
                .set(UPDATE_LOCATION, package.to_str().unwrap())
                .unwrap();
            Self {
                dir,
                public,
                settings,
            }
        }

        pub fn target(&self) -> Target {
            Target {
                public_key: self.public.clone(),
                installed_version: "0.1.0".to_string(),
                program: Some(self.dir.path().join("install/orion.exe")),
                app_dir: Some(self.dir.path().join("app")),
            }
        }

        pub fn installed(&self) -> String {
            std::fs::read_to_string(self.dir.path().join("install/orion.exe")).unwrap()
        }
    }

    fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()).center(),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    fn frame(
        ctx: &egui::Context,
        dialog: &mut UpdateDialog,
        events: Vec<egui::Event>,
    ) -> Vec<(String, egui::Pos2)> {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            events,
            ..Default::default()
        };
        dialog.filter_modal_input(&mut input);
        let out = ctx.run(input, |ctx| {
            dialog.render(ctx, false);
        });
        let mut texts = Vec::new();
        out.shapes
            .iter()
            .for_each(|s| collect(&s.shape, &mut texts));
        texts
    }

    /// Frames until the background work is done and the window has its size.
    fn settle(ctx: &egui::Context, dialog: &mut UpdateDialog) -> Vec<(String, egui::Pos2)> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while dialog.busy() && std::time::Instant::now() < deadline {
            frame(ctx, dialog, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        frame(ctx, dialog, vec![]);
        frame(ctx, dialog, vec![]);
        frame(ctx, dialog, vec![])
    }

    fn says(texts: &[(String, egui::Pos2)], part: &str) -> bool {
        texts.iter().any(|(t, _)| t.contains(part))
    }

    fn click(
        ctx: &egui::Context,
        dialog: &mut UpdateDialog,
        texts: &[(String, egui::Pos2)],
        label: &str,
    ) {
        let pos = texts.iter().find(|(t, _)| t == label).unwrap().1;
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, dialog, vec![egui::Event::PointerMoved(pos)]);
        frame(ctx, dialog, vec![button(true)]);
        frame(ctx, dialog, vec![button(false)]);
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn open(f: &Fixture) -> (egui::Context, UpdateDialog) {
        let ctx = egui::Context::default();
        let mut dialog = UpdateDialog {
            target: f.target(),
            ..Default::default()
        };
        dialog.check(&f.settings, &ctx, None);
        (ctx, dialog)
    }

    #[test]
    fn test_ver_23_ten_updates_show_notes_and_install_only_on_confirm() {
        for trial in 0..10 {
            let f = Fixture::new();
            let (ctx, mut dialog) = open(&f);
            let texts = settle(&ctx, &mut dialog);
            assert!(says(&texts, "ORION v0.2.0 is available"), "{texts:?}");
            assert!(says(&texts, NOTES), "{texts:?}");
            assert_eq!(f.installed(), "old", "nothing installs by itself");
            // Without a confirmation: Enter on the default, Escape, or Not now.
            match trial % 3 {
                0 => drop(frame(&ctx, &mut dialog, vec![key(egui::Key::Enter)])),
                1 => drop(frame(&ctx, &mut dialog, vec![key(egui::Key::Escape)])),
                _ => click(&ctx, &mut dialog, &texts, NOT_NOW_LABEL.get()),
            }
            settle(&ctx, &mut dialog);
            assert!(!dialog.open, "trial {trial}: the safe choice closes");
            assert_eq!(f.installed(), "old", "trial {trial}");
            // With a confirmation it installs.
            dialog.check(&f.settings, &ctx, None);
            let texts = settle(&ctx, &mut dialog);
            click(&ctx, &mut dialog, &texts, INSTALL_LABEL.get());
            let texts = settle(&ctx, &mut dialog);
            assert!(says(&texts, "ORION v0.2.0 is installed"), "{texts:?}");
            assert_eq!(f.installed(), "new");
        }
    }

    #[test]
    fn test_ver_22_no_source_says_so_and_checks_nothing() {
        let ctx = egui::Context::default();
        let mut dialog = UpdateDialog::default();
        dialog.check(&Values::default(), &ctx, None);
        assert!(!dialog.busy());
        let texts = settle(&ctx, &mut dialog);
        assert!(says(&texts, "No update source is set"), "{texts:?}");
    }

    #[test]
    fn test_ver_22_a_url_offer_downloads_only_after_confirm() {
        use std::io::{Read, Write};
        let f = Fixture::new();
        let package = f.dir.path().join("updates");
        let feed = serde_json::to_vec(
            &release_update::source::build_feed(std::slice::from_ref(&package)).unwrap(),
        )
        .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap();
                let path = String::from_utf8_lossy(&buf[..n])
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .to_string();
                let body = if path == "/feed.json" {
                    feed.clone()
                } else {
                    std::fs::read(package.join("orion.exe")).unwrap()
                };
                let _ = write!(stream, "HTTP/1.0 200 OK\r\n\r\n");
                let _ = stream.write_all(&body);
                tx.send(path).unwrap();
            }
        });
        let mut settings = Values::default();
        settings.set(UPDATE_SOURCE, "URL").unwrap();
        settings
            .set(
                UPDATE_LOCATION,
                &format!("http://127.0.0.1:{port}/feed.json"),
            )
            .unwrap();
        let ctx = egui::Context::default();
        let mut dialog = UpdateDialog {
            target: f.target(),
            ..Default::default()
        };
        dialog.check(&settings, &ctx, None);
        let texts = settle(&ctx, &mut dialog);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), ["/feed.json"]);
        click(&ctx, &mut dialog, &texts, INSTALL_LABEL.get());
        let texts = settle(&ctx, &mut dialog);
        assert!(says(&texts, "is installed"), "{texts:?}");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), ["/updates/orion.exe"]);
        assert_eq!(f.installed(), "new");
    }
}
