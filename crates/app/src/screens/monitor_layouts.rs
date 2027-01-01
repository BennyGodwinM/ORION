//! MON-23: saved monitoring layouts. A layout is the set of views Run & Monitor shows: which
//! residual fields are cleared from the plot, whether it shows initial or final residuals, which
//! probe field is plotted, and the criterion typed for each plotted value. The user saves the
//! current views under a name and loads them again, for a new run or the next session.
//!
//! The layouts live in the app's state file, so they survive a restart. Saving under a name that
//! is already used asks first; loading never changes a run, only what is shown.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The longest layout name (so the list stays readable).
pub const MAX_NAME_CHARS: usize = 40;

pub const NAME_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.name_label");
pub const SAVE_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.save_label");
pub const REPLACE_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.replace_label");
pub const KEEP_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.keep_label");
pub const DELETE_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.delete_label");
pub const KEEP_DELETE_LABEL: ui_text::Text = ui_text::text!("monitor_layouts.keep_delete_label");
pub const HEADING: ui_text::Text = ui_text::text!("monitor_layouts.heading");
pub const NONE_SAVED: ui_text::Text = ui_text::text!("monitor_layouts.none_saved");

/// The views a layout holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorLayout {
    /// Residual fields cleared from the plot.
    pub hidden_residuals: Vec<String>,
    /// `initial` or `final`.
    pub residual_kind: String,
    /// `p` or `U`.
    pub probe_field: String,
    /// The criterion typed for each plotted value, by name.
    pub value_criteria: BTreeMap<String, String>,
}

/// What is wrong with a layout name, naming the fix (shown next to the field).
pub fn name_problem(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return Some(ui_text::tr!("monitor_layouts.type_a_name_for_the_layout").to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Some(ui_text::tr!(
            "monitor_layouts.the_name_is_longer_than_characters",
            MAX_NAME_CHARS = MAX_NAME_CHARS
        ));
    }
    None
}

/// The saved layouts and the state of the Save form.
#[derive(Clone, Debug, Default)]
pub struct LayoutPanel {
    /// The name being typed.
    pub name_text: String,
    pub error: Option<String>,
    /// A name that already exists and awaits the user's answer to "replace it?".
    pub replace_pending: Option<String>,
    pub note: Option<String>,
    pub focus_keep: bool,
    /// A layout the user asked to delete; awaits the answer to "delete it?" (the safe answer,
    /// keep, is the default and Escape).
    pub delete_pending: Option<String>,
    pub focus_keep_delete: bool,
}

impl LayoutPanel {
    /// Saves `layout` under the typed name in `store`. A name already in use is not replaced:
    /// `replace_pending` is set and the next call with `replace` true does it. Returns whether
    /// the layout was stored.
    pub fn save(
        &mut self,
        store: &mut BTreeMap<String, MonitorLayout>,
        layout: MonitorLayout,
        replace: bool,
    ) -> bool {
        self.note = None;
        let name = self.name_text.trim().to_string();
        if let Some(problem) = name_problem(&name) {
            self.error = Some(problem);
            return false;
        }
        self.error = None;
        if store.contains_key(&name) && !replace {
            self.replace_pending = Some(name);
            self.focus_keep = true;
            return false;
        }
        self.replace_pending = None;
        store.insert(name.clone(), layout);
        self.note = Some(ui_text::tr!("monitor_layouts.layout_saved", name = name));
        true
    }

    /// Asks to delete the layout `name`: nothing is removed until `delete` is called.
    pub fn ask_delete(&mut self, name: &str) {
        self.note = None;
        self.delete_pending = Some(name.to_string());
        self.focus_keep_delete = true;
    }

    /// Deletes the layout awaiting an answer. Returns whether one was removed.
    pub fn delete(&mut self, store: &mut BTreeMap<String, MonitorLayout>) -> bool {
        let Some(name) = self.delete_pending.take() else {
            return false;
        };
        let removed = store.remove(&name).is_some();
        if removed {
            self.note = Some(ui_text::tr!("monitor_layouts.layout_deleted", name = name));
        }
        removed
    }

    pub fn cancel_delete(&mut self) {
        if let Some(name) = self.delete_pending.take() {
            self.note = Some(ui_text::tr!("monitor_layouts.layout_was_kept", name = name));
        }
    }

    pub fn cancel_replace(&mut self) {
        self.replace_pending = None;
        self.note = Some(ui_text::tr!("monitor_layouts.the_existing_layout_was_kept").to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(kind: &str) -> MonitorLayout {
        MonitorLayout {
            hidden_residuals: vec!["Ux".into()],
            residual_kind: kind.into(),
            probe_field: "U".into(),
            value_criteria: BTreeMap::from([("Cl".to_string(), "0.001".to_string())]),
        }
    }

    #[test]
    fn test_mon_23_names_are_checked_with_the_fix() {
        assert!(name_problem("").unwrap().contains("Type a name"));
        assert!(name_problem("   ").is_some());
        assert!(name_problem(&"x".repeat(41)).unwrap().contains("Shorten"));
        assert!(name_problem("Pressure and forces").is_none());
    }

    #[test]
    fn test_mon_23_a_used_name_asks_before_it_replaces() {
        let mut store = BTreeMap::new();
        let mut panel = LayoutPanel {
            name_text: "A".into(),
            ..Default::default()
        };
        assert!(panel.save(&mut store, layout("initial"), false));
        assert!(!panel.save(&mut store, layout("final"), false));
        assert_eq!(panel.replace_pending.as_deref(), Some("A"));
        assert_eq!(store["A"].residual_kind, "initial", "nothing replaced yet");
        assert!(panel.save(&mut store, layout("final"), true));
        assert_eq!(store["A"].residual_kind, "final");
        panel.name_text = "B".into();
        assert!(panel.save(&mut store, layout("initial"), false));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn test_mon_23_delete_asks_first_and_keeping_is_the_safe_answer() {
        let mut store = BTreeMap::from([("A".to_string(), layout("initial"))]);
        let mut panel = LayoutPanel::default();
        panel.ask_delete("A");
        assert_eq!(panel.delete_pending.as_deref(), Some("A"));
        assert!(store.contains_key("A"), "nothing is removed by asking");
        panel.cancel_delete();
        assert!(store.contains_key("A") && panel.delete_pending.is_none());
        assert!(panel.note.as_deref().unwrap().contains("kept"));
        panel.ask_delete("A");
        assert!(panel.delete(&mut store));
        assert!(store.is_empty());
        assert!(
            !panel.delete(&mut store),
            "nothing pending, nothing removed"
        );
    }
}
