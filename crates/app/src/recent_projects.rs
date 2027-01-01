//! BAS-04: the recent-projects list — the last `MAX_RECENT` projects opened or created, newest
//! first, kept in the app's own state file. A listed project whose file has since gone is shown
//! with a "missing" flag and cannot be opened from the list; it never crashes the list.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// BAS-04.1: how many projects the list keeps.
pub const MAX_RECENT: usize = 10;

/// One remembered project: its folder and name (the project file is
/// `<dir>/<name>.orion.json`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct RecentProject {
    pub dir: PathBuf,
    pub name: String,
}

impl RecentProject {
    pub fn project_file(&self) -> PathBuf {
        project_store::project_file::project_file_path(&self.dir, &self.name)
    }

    /// BAS-04.2: whether the project file is still there.
    pub fn exists(&self) -> bool {
        self.project_file().is_file()
            || project_store::project_file::legacy_project_file_path(&self.dir, &self.name)
                .is_file()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(transparent)]
pub struct RecentProjects {
    entries: Vec<RecentProject>,
}

impl RecentProjects {
    /// Moves (or adds) `dir`/`name` to the top; the oldest entry past `MAX_RECENT` drops off.
    pub fn record(&mut self, dir: &Path, name: &str) {
        self.entries
            .retain(|e| !(same_dir(&e.dir, dir) && e.name.eq_ignore_ascii_case(name)));
        self.entries.insert(
            0,
            RecentProject {
                dir: dir.to_path_buf(),
                name: name.to_string(),
            },
        );
        self.entries.truncate(MAX_RECENT);
    }

    /// Takes a project off the list (the user removed a missing one).
    pub fn remove(&mut self, dir: &Path, name: &str) {
        self.entries
            .retain(|e| !(same_dir(&e.dir, dir) && e.name == name));
    }

    /// Newest first. A list read from an older or hand-edited state file may be longer than
    /// `MAX_RECENT`; only the first `MAX_RECENT` are ever shown.
    pub fn entries(&self) -> &[RecentProject] {
        &self.entries[..self.entries.len().min(MAX_RECENT)]
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Windows paths compare without regard to case.
fn same_dir(a: &Path, b: &Path) -> bool {
    let (a, b) = (a.to_string_lossy(), b.to_string_lossy()); // path-ok: compared, never shown
    a.eq_ignore_ascii_case(&b)
}

/// What the user chose in the list this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentAction {
    Open(RecentProject),
    Remove(RecentProject),
}

/// The id of the button that opens recent entry `index` (for keyboard tests).
pub fn open_button_id(index: usize) -> egui::Id {
    egui::Id::new(("recent_project_open", index))
}

/// BAS-04: renders the list under a "Recent projects" heading. Each existing project is a button
/// that opens it (with its folder name beside it, never the full path in an error); a missing
/// one is flagged "(missing)" with a "Remove from list" button instead. Nothing is shown when
/// the list is empty.
pub fn render(ui: &mut egui::Ui, recent: &RecentProjects) -> Option<RecentAction> {
    if recent.is_empty() {
        return None;
    }
    let mut action = None;
    ui.add_space(8.0);
    ui.strong(ui_text::tr!("recent_projects.recent_projects"));
    for (index, entry) in recent.entries().iter().enumerate() {
        let folder = entry
            .dir
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            if entry.exists() {
                let button = ui
                    .push_id(open_button_id(index), |ui| ui.button(&entry.name))
                    .inner
                    // path-ok: the hover names where the user's own project is; no error text.
                    .on_hover_text(entry.project_file().to_string_lossy().into_owned());
                if button.clicked() {
                    action = Some(RecentAction::Open(entry.clone()));
                }
                ui.weak(ui_text::tr!("recent_projects.in", folder = folder));
            } else {
                ui.label(ui_text::tr!("recent_projects.missing", entry = entry.name));
                ui.weak(ui_text::tr!("recent_projects.was_in", folder = folder));
                if ui
                    .small_button(ui_text::tr!("recent_projects.remove_from_list"))
                    .clicked()
                {
                    action = Some(RecentAction::Remove(entry.clone()));
                }
            }
        });
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("orion-recent-{label}-{}", std::process::id()))
    }

    /// BAS-04.1: opening 12 projects leaves the last 10, newest first; reopening one moves it
    /// to the top without a duplicate.
    #[test]
    fn test_bas_04_list_keeps_the_last_ten() {
        let mut recent = RecentProjects::default();
        let dir = PathBuf::from("C:\\projects");
        for i in 0..12 {
            recent.record(&dir, &format!("p{i}"));
        }
        let names: Vec<&str> = recent.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names.len(), 10);
        assert_eq!(names[0], "p11");
        assert_eq!(names[9], "p2");
        recent.record(&PathBuf::from("c:\\PROJECTS"), "p5");
        let names: Vec<&str> = recent.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names.len(), 10);
        assert_eq!(names[0], "p5");
        assert_eq!(names.iter().filter(|n| **n == "p5").count(), 1);
    }

    /// BAS-04.2: a listed project whose file was deleted is flagged, not opened, and the list
    /// still renders (no crash); "Remove from list" takes it off.
    #[test]
    fn test_bas_04_missing_file_is_flagged_without_a_crash() {
        let dir = unique_dir("missing");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kept.orion.json"), "{}").unwrap();
        let mut recent = RecentProjects::default();
        recent.record(&dir, "deleted");
        recent.record(&dir, "kept");

        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert_eq!(render(ui, &recent), None);
            });
        });
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                texts.push(t.galley.text().to_string());
            }
        }
        assert!(texts.iter().any(|t| t == "deleted (missing)"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "kept"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Remove from list"), "{texts:?}");

        recent.remove(&dir, "deleted");
        assert_eq!(recent.entries().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The list survives the state file: it serializes as a plain array, and a state file
    /// without it loads as an empty list.
    #[test]
    fn test_bas_04_list_round_trips_through_json() {
        let mut recent = RecentProjects::default();
        recent.record(Path::new("C:\\p"), "wing");
        let json = serde_json::to_string(&recent).unwrap();
        assert!(json.starts_with('['), "{json}");
        let back: RecentProjects = serde_json::from_str(&json).unwrap();
        assert_eq!(back, recent);
    }
}
