//! The project's parallel core count (TOR-02-beIdTso / TOR-04-RGQuJRC): one value shared by
//! parallel meshing (S-02) and a parallel solve (S-04), defaulting to this machine's physical
//! cores minus one. When the physical core count cannot be detected there is no default — the
//! field is empty with the reason shown, and a run is refused until a count is entered.

/// The highest core count ORION will decompose a case into.
pub const MAX_CORES: u32 = 256;

/// The inline error for a core-count entry that is not a whole number in range.
pub const CORE_COUNT_ERROR: &str = "Enter a whole number of cores from 1 to 256.";

/// This machine's physical core count, as the app detects it.
#[cfg(not(test))]
pub fn detected_physical_cores() -> Result<u32, String> {
    wsl2_bridge::physical_core_count()
}

/// Unit tests must not depend on the machine they run on (a CI runner's core count differs
/// from a workstation's), so they all see one fixed count; tests about detection inject their
/// own through `OrionApp::set_detected_physical_cores` / `CoreCountField::from_detection`.
#[cfg(test)]
pub fn detected_physical_cores() -> Result<u32, String> {
    Ok(TEST_PHYSICAL_CORES)
}

/// The physical core count every unit test sees (a 2-core machine: default 1 core).
#[cfg(test)]
pub const TEST_PHYSICAL_CORES: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreCountField {
    /// The valid core count, or `None` while the field is empty or invalid.
    pub value: Option<u32>,
    /// The field's text exactly as shown/typed.
    pub text: String,
    /// Why there is no value: detection failed, or the typed text is invalid (shown inline).
    pub problem: Option<String>,
}

impl CoreCountField {
    /// The default for a machine whose physical core count detection returned `detected`:
    /// physical cores − 1 (at least 1), or — when detection failed — no value and the reason.
    pub fn from_detection(detected: Result<u32, String>) -> Self {
        match detected {
            Ok(physical) => Self::fixed(wsl2_bridge::default_core_count_from(physical)),
            Err(e) => Self {
                value: None,
                text: String::new(),
                problem: Some(format!(
                    "Could not detect this computer's physical core count ({e}). Enter a core \
                     count from 1 to {MAX_CORES}."
                )),
            },
        }
    }

    /// The default for this machine (`wsl2_bridge::physical_core_count`).
    pub fn detect() -> Self {
        Self::from_detection(detected_physical_cores())
    }

    /// A field holding exactly `n` cores.
    pub fn fixed(n: u32) -> Self {
        Self {
            value: Some(n),
            text: n.to_string(),
            problem: None,
        }
    }

    /// Sets the field to `n` cores (as if typed).
    pub fn set(&mut self, n: u32) {
        *self = Self::fixed(n);
    }

    fn parse_text(&mut self) {
        match self.text.trim().parse::<u32>() {
            Ok(n) if (1..=MAX_CORES).contains(&n) => {
                self.value = Some(n);
                self.problem = None;
            }
            _ => {
                self.value = None;
                self.problem = Some(CORE_COUNT_ERROR.to_string());
            }
        }
    }

    /// The labelled field, its inline problem (if any) beside it. Returns whether the value
    /// changed this frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, label: &str, id: egui::Id) -> bool {
        let before = self.value;
        ui.horizontal(|ui| {
            let label = ui.label(label);
            let response = ui
                .add(
                    egui::TextEdit::singleline(&mut self.text)
                        .id(id)
                        .desired_width(48.0),
                )
                .on_hover_text(
                    "How many CPU cores meshing and the solver run on; a whole number from 1 up",
                )
                .labelled_by(label.id);
            if response.changed() {
                self.parse_text();
            }
            if let Some(problem) = &self.problem {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
        });
        self.value != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TOR-04-RGQuJRC: 8 physical cores default to 7; a failed detection leaves no value and
    /// says why — never a silent fallback count.
    #[test]
    fn test_default_from_detection() {
        assert_eq!(
            CoreCountField::from_detection(Ok(8)),
            CoreCountField::fixed(7)
        );
        let failed = CoreCountField::from_detection(Err("no layout".to_string()));
        assert_eq!(failed.value, None);
        assert_eq!(failed.text, "");
        assert!(failed.problem.unwrap().contains("no layout"));
    }

    #[test]
    fn test_typed_text_is_validated() {
        let mut field = CoreCountField::fixed(3);
        for (text, value) in [("4", Some(4)), ("0", None), ("x", None), ("257", None)] {
            field.text = text.to_string();
            field.parse_text();
            assert_eq!(field.value, value, "{text}");
            assert_eq!(field.problem.is_some(), value.is_none(), "{text}");
        }
    }
}
