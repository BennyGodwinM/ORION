//! PRJ-10: notes and tags on a project, on its study cases and on its runs.
//!
//! Kept in `<project>.notes.json` beside the project file, so they stay after a restart, are
//! copied by Save As and travel with a zip of the project folder. A note is free text; a tag is
//! one short word or phrase. Search (PRJ-11) reads both.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// The longest note, in characters.
pub const MAX_NOTE_CHARS: usize = 20_000;
/// The longest tag, in characters.
pub const MAX_TAG_CHARS: usize = 40;
/// The most tags on one item.
pub const MAX_TAGS: usize = 50;

/// What a note or tag is attached to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The project itself.
    Project,
    /// A study case, by its folder name (`case-004`).
    Case(String),
    /// A run, by its Run History id (`run-1`).
    Run(String),
}

/// The note and tags of one item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Note {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.tags.is_empty()
    }

    /// Whether the note carries `tag` (compared ignoring case).
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t.eq_ignore_ascii_case(tag.trim()))
    }
}

/// Every note and tag of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotations {
    #[serde(default)]
    pub project: Note,
    #[serde(default)]
    pub cases: BTreeMap<String, Note>,
    #[serde(default)]
    pub runs: BTreeMap<String, Note>,
}

/// What is wrong with `tag`, naming the fix; `None` when it is usable.
pub fn tag_problem(tag: &str) -> Option<String> {
    let t = tag.trim();
    if t.is_empty() {
        Some(ui_text::tr!("project_store.annotations.a_tag_cannot_be_empty_type").into())
    } else if t.chars().count() > MAX_TAG_CHARS {
        Some(ui_text::tr!(
            "project_store.annotations.a_tag_can_have_at_most",
            MAX_TAG_CHARS = MAX_TAG_CHARS
        ))
    } else if t.chars().any(|c| c.is_control() || c == ',') {
        Some(ui_text::tr!("project_store.annotations.a_tag_cannot_contain_a_comma").into())
    } else {
        None
    }
}

impl Annotations {
    /// `<project>.notes.json` beside the project file.
    pub fn path(project_dir: &Path, project_name: &str) -> PathBuf {
        project_dir.join(format!("{project_name}.notes.json"))
    }

    /// The project's notes; none when it has no notes file.
    pub fn load(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        let path = Self::path(project_dir, project_name);
        if !path.exists() {
            return Ok(Self::default());
        }
        crate::atomic_write::load_json(&path)
    }

    pub fn is_empty(&self) -> bool {
        self.project.is_empty() && self.cases.is_empty() && self.runs.is_empty()
    }

    /// Saves the notes; with none the file is removed, so nothing is left behind.
    pub fn save(&self, project_dir: &Path, project_name: &str) -> io::Result<()> {
        let path = Self::path(project_dir, project_name);
        if self.is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        crate::atomic_write::save_json(&path, self)
    }

    /// The note of `target`, empty when it has none.
    pub fn note(&self, target: &Target) -> Note {
        match target {
            Target::Project => Some(&self.project),
            Target::Case(id) => self.cases.get(id),
            Target::Run(id) => self.runs.get(id),
        }
        .cloned()
        .unwrap_or_default()
    }

    fn edit(&mut self, target: &Target, change: impl FnOnce(&mut Note)) {
        match target {
            Target::Project => change(&mut self.project),
            Target::Case(id) => {
                let note = self.cases.entry(id.clone()).or_default();
                change(note);
                if note.is_empty() {
                    self.cases.remove(id);
                }
            }
            Target::Run(id) => {
                let note = self.runs.entry(id.clone()).or_default();
                change(note);
                if note.is_empty() {
                    self.runs.remove(id);
                }
            }
        }
    }

    /// Replaces the note's text (an empty text removes it).
    pub fn set_text(&mut self, target: &Target, text: &str) -> Result<(), String> {
        if text.chars().count() > MAX_NOTE_CHARS {
            return Err(ui_text::tr!(
                "project_store.annotations.a_note_can_have_at_most",
                MAX_NOTE_CHARS = MAX_NOTE_CHARS
            ));
        }
        self.edit(target, |n| n.text = text.trim_end().to_string());
        Ok(())
    }

    /// Adds `tag` (not twice, ignoring case).
    pub fn add_tag(&mut self, target: &Target, tag: &str) -> Result<(), String> {
        if let Some(p) = tag_problem(tag) {
            return Err(p);
        }
        let tag = tag.trim().to_string();
        if self.note(target).tags.len() >= MAX_TAGS && !self.note(target).has_tag(&tag) {
            return Err(ui_text::tr!(
                "project_store.annotations.an_item_can_have_at_most",
                MAX_TAGS = MAX_TAGS
            ));
        }
        self.edit(target, |n| {
            if !n.has_tag(&tag) {
                n.tags.push(tag);
            }
        });
        Ok(())
    }

    /// Removes `tag` (ignoring case); `false` when the item did not have it.
    pub fn remove_tag(&mut self, target: &Target, tag: &str) -> bool {
        let had = self.note(target).has_tag(tag);
        let tag = tag.trim().to_string();
        self.edit(target, |n| n.tags.retain(|t| !t.eq_ignore_ascii_case(&tag)));
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orion-notes-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn test_prj_10_notes_and_tags_on_project_case_and_run_survive_a_reload() {
        let d = dir("reload");
        let mut a = Annotations::default();
        a.set_text(&Target::Project, "Wing study for the Q3 review.")
            .unwrap();
        a.add_tag(&Target::Project, "q3").unwrap();
        a.add_tag(&Target::Case("case-004".into()), "stall")
            .unwrap();
        a.set_text(&Target::Case("case-004".into()), "Separates near the flap.")
            .unwrap();
        a.add_tag(&Target::Run("run-2".into()), "Baseline").unwrap();
        a.save(&d, "wing").unwrap();
        let b = Annotations::load(&d, "wing").unwrap();
        assert_eq!(a, b);
        assert_eq!(
            b.note(&Target::Project).text,
            "Wing study for the Q3 review."
        );
        assert!(b.note(&Target::Run("run-2".into())).has_tag("baseline"));
        assert!(b.note(&Target::Run("run-9".into())).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn test_prj_10_tags_are_checked_deduplicated_and_removed_ignoring_case() {
        let mut a = Annotations::default();
        let t = Target::Project;
        assert!(a.add_tag(&t, "").unwrap_err().contains("cannot be empty"));
        assert!(a.add_tag(&t, "a,b").unwrap_err().contains("comma"));
        assert!(a
            .add_tag(&t, &"x".repeat(41))
            .unwrap_err()
            .contains("at most 40"));
        a.add_tag(&t, " Flap ").unwrap();
        a.add_tag(&t, "flap").unwrap();
        assert_eq!(a.project.tags, vec!["Flap".to_string()]);
        assert!(a.remove_tag(&t, "FLAP"));
        assert!(!a.remove_tag(&t, "flap"));
        assert!(a
            .set_text(&t, &"n".repeat(MAX_NOTE_CHARS + 1))
            .unwrap_err()
            .contains("at most"));
    }

    #[test]
    fn test_prj_10_an_emptied_note_leaves_no_entry_and_no_file() {
        let d = dir("empty");
        let mut a = Annotations::default();
        let c = Target::Case("case-001".into());
        a.add_tag(&c, "x").unwrap();
        a.save(&d, "p").unwrap();
        assert!(Annotations::path(&d, "p").is_file());
        a.remove_tag(&c, "x");
        assert!(a.cases.is_empty());
        a.save(&d, "p").unwrap();
        assert!(!Annotations::path(&d, "p").exists());
        assert_eq!(Annotations::load(&d, "p").unwrap(), Annotations::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}
