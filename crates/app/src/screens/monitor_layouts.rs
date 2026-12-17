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

pub const NAME_LABEL: &str = "Layout name";
pub const SAVE_LABEL: &str = "Save layout";
pub const REPLACE_LABEL: &str = "Replace layout";
pub const KEEP_LABEL: &str = "Keep existing layout";
pub const HEADING: &str = "Monitoring layouts";
pub const NONE_SAVED: &str = "No layout is saved yet. Type a name and press Save layout.";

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
        return Some("Type a name for the layout, such as \"Pressure and forces\".".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Some(format!(
            "The name is longer than {MAX_NAME_CHARS} characters. Shorten it."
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
        self.note = Some(format!("Layout '{name}' saved."));
        true
    }

    pub fn cancel_replace(&mut self) {
        self.replace_pending = None;
        self.note = Some("The existing layout was kept.".to_string());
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
}
