//! F13 (full-app test) / UIX-21: File > Open Example… — the ready-to-run examples the installer
//! puts in the `examples` folder beside `orion.exe`, opened from inside ORION.
//!
//! Each example is a folder `<id>/` holding `example.toml` (its manifest: title, goal, solver)
//! and `<id>.case/` (the OpenFOAM case). Opening one imports a copy of the case into
//! `Documents/ORION/Examples` (the install folder is never written), the same import File >
//! Import OpenFOAM Case… makes, and opens the new project.

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// The menu item and command-palette entry.
// not-ui-text: a command name, as the palette and keymap list it.
pub const OPEN_EXAMPLE_LABEL: &str = "Open Example…";

/// Stands in for the examples folder (tests and the tutorial-video recorder).
pub const FOLDER_ENV: &str = "ORION_EXAMPLES_DIR";

/// One example, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Example {
    pub id: String,
    pub title: String,
    pub goal: String,
    /// The solver or application the example shows (the manifest's `catalogue`).
    pub catalogue: String,
    /// The example's OpenFOAM case folder.
    pub case_dir: PathBuf,
}

#[derive(Deserialize)]
struct Manifest {
    id: String,
    title: String,
    goal: String,
    catalogue: String,
}

/// Where the installed examples are: `ORION_EXAMPLES_DIR` when set, else `examples` beside
/// the program. A development build run from the source tree falls back to the pack in
/// `docs/examples/pack`.
pub fn folder() -> PathBuf {
    if let Some(dir) = std::env::var_os(FOLDER_ENV) {
        return PathBuf::from(dir);
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("examples")));
    if let Some(dir) = &beside {
        if !list(dir).is_empty() {
            return dir.clone();
        }
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
    if source.is_dir() {
        return source;
    }
    beside.unwrap_or_default()
}

/// Where opened examples are copied: `Documents/ORION/Examples`.
pub fn copies_folder() -> PathBuf {
    dirs::document_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("ORION")
        .join("Examples")
}

/// The examples in `folder`, grouped by solver in the order of their catalogue names, then by
/// title. A folder without a readable manifest or without its case is left out.
pub fn list(folder: &Path) -> Vec<Example> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut examples: Vec<Example> = entries
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let text = std::fs::read_to_string(dir.join("example.toml")).ok()?;
            let manifest: Manifest = toml::from_str(&text).ok()?;
            let case_dir = dir.join(format!("{}.case", manifest.id));
            case_dir.is_dir().then_some(Example {
                id: manifest.id,
                title: manifest.title,
                goal: manifest.goal,
                catalogue: manifest.catalogue,
                case_dir,
            })
        })
        .collect();
    examples.sort_by(|a, b| {
        (a.catalogue.to_lowercase(), &a.title).cmp(&(b.catalogue.to_lowercase(), &b.title))
    });
    examples
}

/// What the user chose in the picker.
#[derive(Clone, Debug, PartialEq)]
pub enum PickerAction {
    Open(Example),
    Close,
}

/// The "Open Example" picker's state while it is open.
#[derive(Debug)]
pub struct Picker {
    pub examples: Vec<Example>,
    /// The search text: only examples whose title, goal or solver holds it are listed.
    pub filter: String,
    /// Frames left in which the search field asks for focus: a menu that closes as the picker
    /// opens can take focus back in the first frame.
    needs_focus: u8,
    /// The control that opened the picker gets focus back when it closes.
    pub invoker: Option<egui::Id>,
    focus: crate::widgets::modal::ModalFocus,
}

fn filter_field_id() -> egui::Id {
    egui::Id::new("example_picker_filter")
}

fn open_button_id(id: &str) -> egui::Id {
    egui::Id::new(("example_picker_open", id))
}

fn close_button_id() -> egui::Id {
    egui::Id::new("example_picker_close")
}

impl Picker {
    pub fn new(examples: Vec<Example>, invoker: Option<egui::Id>) -> Self {
        Self {
            examples,
            filter: String::new(),
            needs_focus: 3,
            invoker,
            focus: Default::default(),
        }
    }

    /// Call from `raw_input_hook` while the picker is open (Tab stays inside it).
    pub fn filter_input(&mut self, raw_input: &mut egui::RawInput) {
        self.focus.filter_input(raw_input);
    }

    fn shown(&self) -> Vec<&Example> {
        let needle = self.filter.trim().to_lowercase();
        self.examples
            .iter()
            .filter(|e| {
                needle.is_empty()
                    || e.title.to_lowercase().contains(&needle)
                    || e.goal.to_lowercase().contains(&needle)
                    || e.catalogue.to_lowercase().contains(&needle)
            })
            .collect()
    }

    /// The picker as a modal dialog: a search field, the examples grouped by solver (each with
    /// its Open button and goal), and Close. Escape closes it; focus starts in the search field.
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<PickerAction> {
        let mut action = None;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            action = Some(PickerAction::Close);
        }
        crate::widgets::modal::backdrop(ctx, "example_picker_backdrop");
        let mut order = vec![filter_field_id()];
        let max_height = (ctx.screen_rect().height() - 400.0).clamp(160.0, 520.0);
        crate::widgets::modal::dialog_window(ui_text::tr!("example_library.title")).show(
            ctx,
            |ui| {
                ui.set_width(640.0);
                ui.heading(ui_text::tr!("example_library.title"));
                ui.add(egui::Label::new(ui_text::tr!("example_library.intro")).wrap());
                ui.add_space(4.0);
                let label = ui.label(ui_text::tr!("example_library.search"));
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .id(filter_field_id())
                            .hint_text(ui_text::tr!("example_library.search_hint"))
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id);
                if self.needs_focus > 0 {
                    self.needs_focus -= 1;
                    if field.has_focus() {
                        self.needs_focus = 0;
                    } else {
                        field.request_focus();
                    }
                }
                ui.separator();
                let shown: Vec<Example> = self.shown().into_iter().cloned().collect();
                egui::ScrollArea::vertical()
                    .max_height(max_height)
                    .min_scrolled_height(max_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.examples.is_empty() {
                            ui.add(
                                egui::Label::new(ui_text::tr!("example_library.none_installed"))
                                    .wrap(),
                            );
                        } else if shown.is_empty() {
                            ui.label(ui_text::tr!("example_library.none_match"));
                        }
                        let mut group = None;
                        for example in &shown {
                            if group != Some(&example.catalogue) {
                                group = Some(&example.catalogue);
                                ui.add_space(6.0);
                                ui.strong(&example.catalogue);
                            }
                            ui.horizontal(|ui| {
                                let open = ui
                                    .push_id(open_button_id(&example.id), |ui| {
                                        ui.button(ui_text::tr!("example_library.open"))
                                    })
                                    .inner
                                    .on_hover_text(ui_text::tr!(
                                        "example_library.open_hover",
                                        title = example.title
                                    ));
                                order.push(open.id);
                                if open.clicked() {
                                    action = Some(PickerAction::Open((*example).clone()));
                                }
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(&example.title).wrap());
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(&example.goal).weak())
                                            .wrap(),
                                    );
                                });
                            });
                        }
                    });
                ui.separator();
                let close = ui.push_id(close_button_id(), |ui| {
                    ui.button(ui_text::tr!("example_library.close"))
                });
                order.push(close.inner.id);
                if close.inner.clicked() {
                    action = Some(PickerAction::Close);
                }
            },
        );
        self.focus.cycle(ctx, &order);
        if action.is_some() {
            if let Some(invoker) = self.invoker {
                ctx.memory_mut(|m| m.request_focus(invoker));
            }
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F13: the examples shipped in the source tree (the pack the installer copies beside
    /// `orion.exe`) are all listed, each with its case, grouped by solver.
    #[test]
    fn test_f13_the_pack_is_listed() {
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
        let examples = list(&pack);
        assert!(examples.len() >= 20, "{} examples", examples.len());
        assert!(examples.iter().all(|e| e.case_dir.is_dir()));
        let step = examples
            .iter()
            .find(|e| e.id == "rhopimplefoam-step")
            .expect("the rhoPimpleFoam step is listed");
        assert_eq!(step.catalogue, "rhoPimpleFoam");
        let groups: Vec<String> = examples
            .iter()
            .map(|e| e.catalogue.to_lowercase())
            .collect();
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted);
    }

    /// F13: a folder with no examples lists none, and a folder without a case is left out.
    #[test]
    fn test_f13_missing_or_broken_examples_are_left_out() {
        let dir = std::env::temp_dir().join(format!("orion-examples-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(list(&dir).is_empty());
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(
            dir.join("a/example.toml"),
            "id = \"a\"\ntitle = \"A\"\ngoal = \"G\"\ncatalogue = \"icoFoam\"\n",
        )
        .unwrap();
        assert!(list(&dir).is_empty(), "no a.case folder");
        std::fs::create_dir_all(dir.join("a/a.case")).unwrap();
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// F13: the search keeps the examples whose title, goal or solver holds the text.
    #[test]
    fn test_f13_search_filters_the_list() {
        let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/pack");
        let mut picker = Picker::new(list(&pack), None);
        let all = picker.shown().len();
        picker.filter = "interfoam".into();
        let shown = picker.shown();
        assert!(!shown.is_empty() && shown.len() < all);
        assert!(shown.iter().all(|e| e.catalogue == "interFoam"));
    }
}
