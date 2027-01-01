//! UIX-37: option panels. A panel with more than 12 options groups them in collapsible sections,
//! keeps its advanced options hidden until the user turns on the panel's advanced toggle, and has
//! a search box that finds an option by name.
//!
//! `options.csv` (spec A.3) is the one list of the options a panel shows: id, panel, section,
//! label and a flag, `basic` or `advanced`. A row without a valid flag is a build-time test
//! failure (`test_uix_37_every_option_has_a_flag`). The panels read their sections and the search
//! from this list, so a panel cannot show an option the list does not know.

use crate::widgets::group::GroupExt;
use std::sync::OnceLock;

/// The text of `options.csv`.
pub const OPTIONS_CSV: &str = include_str!("../options.csv");

/// The most options a panel may show outside a collapsible section (UIX-37.1).
pub const MAX_UNGROUPED: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionRow {
    pub id: String,
    pub panel: String,
    pub section: String,
    pub label: String,
    pub advanced: bool,
}

/// Parses `options.csv`. A row with the wrong number of columns or a flag that is not `basic` or
/// `advanced` is an error naming its line.
pub fn parse(text: &str) -> Result<Vec<OptionRow>, String> {
    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(str::trim).collect();
        let [id, panel, section, label, flag] = cols[..] else {
            return Err(ui_text::tr!(
                "option_panel.options_csv_line_expected_5_columns",
                n = n + 1
            ));
        };
        let advanced = match flag {
            "advanced" => true,
            "basic" => false,
            other => {
                return Err(ui_text::tr!(
                    "option_panel.options_csv_line_option_has_the",
                    n = n + 1,
                    id = id,
                    other = other
                ))
            }
        };
        rows.push(OptionRow {
            id: id.into(),
            panel: panel.into(),
            section: section.into(),
            label: label.into(),
            advanced,
        });
    }
    Ok(rows)
}

/// Every option of the shipped list.
pub fn all() -> &'static [OptionRow] {
    static ROWS: OnceLock<Vec<OptionRow>> = OnceLock::new();
    ROWS.get_or_init(|| parse(OPTIONS_CSV).expect("the shipped options.csv is valid"))
}

/// The options of one panel, in list order.
pub fn of_panel(panel: &str) -> Vec<&'static OptionRow> {
    all().iter().filter(|r| r.panel == panel).collect()
}

/// A panel's search box text and advanced toggle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelView {
    pub query: String,
    pub show_advanced: bool,
}

impl PanelView {
    /// The options of `panel` whose label contains the search text (any case). Advanced options
    /// are left out while the toggle is off. An empty search finds every shown option.
    pub fn found(&self, panel: &str) -> Vec<&'static OptionRow> {
        let needle = self.query.trim().to_lowercase();
        of_panel(panel)
            .into_iter()
            .filter(|r| self.show_advanced || !r.advanced)
            .filter(|r| needle.is_empty() || r.label.to_lowercase().contains(&needle))
            .collect()
    }

    /// How many advanced options of `panel` match the search but are hidden by the toggle.
    pub fn hidden_matches(&self, panel: &str) -> usize {
        if self.show_advanced {
            return 0;
        }
        let needle = self.query.trim().to_lowercase();
        of_panel(panel)
            .into_iter()
            .filter(|r| r.advanced)
            .filter(|r| needle.is_empty() || r.label.to_lowercase().contains(&needle))
            .count()
    }

    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// Whether the section has an option to show now: shown when the search is empty and the
    /// section has a shown option, or when the search matches one of its options.
    pub fn section_shown(&self, panel: &str, section: &str) -> bool {
        self.found(panel).iter().any(|r| r.section == section)
    }

    /// Whether the panel offers an advanced toggle (it has at least one advanced option).
    pub fn has_advanced(panel: &str) -> bool {
        of_panel(panel).iter().any(|r| r.advanced)
    }

    /// The search box, the advanced toggle (only on a panel that has advanced options), and while
    /// searching a line saying what was found. Returns true if either control changed.
    pub fn header(&mut self, ui: &mut egui::Ui, panel: &str) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(ui_text::tr!(
                "option_panel.search_options",
                panel = ui_text::name_shown(panel)
            ));
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(190.0)
                        .hint_text(ui_text::tr!("option_panel.option_name")),
                )
                .on_hover_text(ui_text::tr!(
                    "option_panel.type_part_of_an_option_s",
                    panel = ui_text::name_shown(panel)
                ))
                .labelled_by(label.id)
                .changed();
            if !self.query.is_empty()
                && ui
                    .button(ui_text::tr!("option_panel.clear_search"))
                    .on_hover_text(ui_text::tr!("option_panel.clear_the_search_text_and_show"))
                    .clicked()
            {
                self.query.clear();
                changed = true;
            }
        });
        if Self::has_advanced(panel) {
            changed |= ui
                .checkbox(
                    &mut self.show_advanced,
                    ui_text::tr!("option_panel.show_advanced_options"),
                )
                .on_hover_text(ui_text::tr!(
                    "option_panel.also_show_the_less_common_options",
                    panel = ui_text::name_shown(panel)
                ))
                .changed();
        }
        if self.searching() {
            let found = self.found(panel);
            if found.is_empty() {
                ui.label(ui_text::tr!(
                    "option_panel.no_option_is_named_like",
                    query = self.query.trim()
                ));
            } else {
                let names: Vec<String> = found
                    .iter()
                    .map(|r| format!("{} ({})", r.label, r.section))
                    .collect();
                ui.label(ui_text::tr!("option_panel.found", names = names.join(", ")));
            }
            let hidden = self.hidden_matches(panel);
            if hidden > 0 {
                ui.label(ui_text::tr!(
                    "option_panel.advanced_option_s_also_match_turn",
                    hidden = hidden
                ));
            }
        }
        changed
    }

    /// A panel that already draws its own collapsing sections: `header` back when the section has
    /// an option to show (open while searching), `None` when the search or the advanced toggle
    /// hides all of it.
    pub fn collapsing(
        &self,
        panel: &str,
        section: &str,
        header: egui::CollapsingHeader,
    ) -> Option<egui::CollapsingHeader> {
        if !self.section_shown(panel, section) {
            return None;
        }
        Some(if self.searching() {
            header.open(Some(true))
        } else {
            header
        })
    }

    /// One collapsible section of `panel`. Nothing is drawn when the section has no option to
    /// show (a search that matches none of its options). While searching, a shown section is
    /// open. Returns whether it was drawn.
    pub fn section(
        &self,
        ui: &mut egui::Ui,
        panel: &str,
        section: &str,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) -> bool {
        if !self.section_shown(panel, section) {
            return false;
        }
        let mut header =
            egui::CollapsingHeader::new(egui::RichText::new(ui_text::name_shown(section)).strong())
                .default_open(true);
        if self.searching() {
            header = header.open(Some(true));
        }
        header.show_remembered_if(
            ui,
            &format!("option_section/{panel}/{section}"),
            !self.searching(),
            add_contents,
        );
        true
    }

    /// As [`PanelView::section`], but the section is a card (a soft surface with the group
    /// header inside it), the way the AVIDES-style screens lay settings out. Wide screens use
    /// this; the narrow tool columns keep `section` so the card margins do not eat their width.
    pub fn section_card(
        &self,
        ui: &mut egui::Ui,
        panel: &str,
        section: &str,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) -> bool {
        if !self.section_shown(panel, section) {
            return false;
        }
        let mut header =
            egui::CollapsingHeader::new(egui::RichText::new(ui_text::name_shown(section)).strong())
                .default_open(true);
        if self.searching() {
            header = header.open(Some(true));
        }
        let key = format!("option_section/{panel}/{section}");
        let remember = !self.searching();
        crate::widgets::shell::card(ui, None, |ui| {
            // The card already sets the group apart; the indent rule would only add a second line.
            ui.visuals_mut().indent_has_left_vline = false;
            header.show_remembered_if(ui, &key, remember, add_contents);
        });
        ui.add_space(8.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A section drawn with `section_card` is shown only when options.csv lists an option in
    /// it, so a section missing from the file is never drawn (the Mesh Workspace's rotating
    /// zones and adaptive refinement were hidden this way). Every literal section name in the
    /// screens that use `section_card` must have a row for its panel.
    #[test]
    fn test_uix_37_every_drawn_section_is_listed_in_options_csv() {
        let screens = [
            include_str!("screens/mesh_workspace.rs"),
            include_str!("screens/post_processing.rs"),
            include_str!("screens/run_monitoring.rs"),
        ];
        let mut checked = 0;
        for src in screens {
            let mut panel: Option<&str> = None;
            for line in src.lines() {
                if let Some(rest) = line.trim().strip_prefix("const PANEL: &str = \"") {
                    panel = rest.split('"').next();
                }
                let Some(rest) = line.split("section_card(ui, PANEL, \"").nth(1) else {
                    continue;
                };
                let section = rest.split('"').next().unwrap();
                let panel = panel.expect("a PANEL constant comes before section_card");
                assert!(
                    all().iter().any(|r| r.panel == panel && r.section == section),
                    "options.csv has no option in {panel} > {section}, so the section is never shown"
                );
                checked += 1;
            }
        }
        assert!(
            checked >= 15,
            "only {checked} sections found: the scan no longer matches"
        );
    }

    #[test]
    fn test_uix_37_every_option_has_a_flag() {
        // Parsing refuses a row with no flag or an unknown one, so a clean parse is the check.
        let rows = parse(OPTIONS_CSV).expect("every row has a flag");
        assert!(!rows.is_empty());
        assert!(parse("id,panel,section,label,flag\na,P,S,L,\n").is_err());
        assert!(parse("id,panel,section,label,flag\na,P,S,L,maybe\n").is_err());
        assert!(parse("id,panel,section,label,flag\na,P,S,L\n").is_err());
    }

    #[test]
    fn test_uix_37_ids_and_labels_are_unique_within_a_panel() {
        let rows = all();
        for (i, a) in rows.iter().enumerate() {
            for b in &rows[i + 1..] {
                assert_ne!(a.id, b.id, "duplicate option id");
                if a.panel == b.panel {
                    assert_ne!(a.label, b.label, "{} lists {} twice", a.panel, a.label);
                }
            }
        }
    }

    #[test]
    fn test_uix_37_no_panel_has_more_than_12_ungrouped_options() {
        // Every row names a section, and the panels draw their options only through sections,
        // so the audit is: no row has an empty section, and no section outgrows what one
        // section may hold on a panel of this size.
        let mut panels: Vec<&str> = all().iter().map(|r| r.panel.as_str()).collect();
        panels.dedup();
        for panel in panels {
            for r in of_panel(panel) {
                assert!(!r.section.is_empty(), "{} has no section", r.label);
            }
            let mut sections: Vec<&str> =
                of_panel(panel).iter().map(|r| r.section.as_str()).collect();
            sections.dedup();
            if of_panel(panel).len() > MAX_UNGROUPED {
                assert!(
                    sections.len() > 1,
                    "{panel} has more than {MAX_UNGROUPED} options in one section"
                );
            }
        }
    }

    #[test]
    fn test_uix_37_advanced_options_are_hidden_until_the_toggle_is_on() {
        let mut view = PanelView::default();
        assert!(view.found("Case Setup").iter().all(|r| !r.advanced));
        assert!(!view.section_shown("Case Setup", "Manual dictionary edits"));
        view.show_advanced = true;
        assert!(view.section_shown("Case Setup", "Manual dictionary edits"));
        // The default shows no advanced option on any panel.
        let by_default = PanelView::default();
        for r in all() {
            if r.advanced {
                assert!(!by_default.found(&r.panel).iter().any(|f| f.id == r.id));
            }
        }
    }

    #[test]
    fn test_uix_37_search_finds_each_of_20_options_by_name() {
        let basic: Vec<&OptionRow> = all().iter().filter(|r| !r.advanced).collect();
        assert!(basic.len() >= 18);
        for r in &basic {
            // By its whole name, and by a lower-case fragment of it.
            let mut view = PanelView {
                query: r.label.clone(),
                show_advanced: false,
            };
            assert!(
                view.found(&r.panel).iter().any(|f| f.id == r.id),
                "{} not found by its name",
                r.label
            );
            view.query = r.label.to_lowercase().chars().take(6).collect();
            assert!(
                view.found(&r.panel).iter().any(|f| f.id == r.id),
                "{} not found by a fragment",
                r.label
            );
        }
        // And the advanced one, once it is shown.
        let view = PanelView {
            query: "generated files".into(),
            show_advanced: true,
        };
        assert_eq!(view.found("Case Setup").len(), 1);
        let hidden = PanelView {
            query: "generated files".into(),
            show_advanced: false,
        };
        assert!(hidden.found("Case Setup").is_empty());
        assert_eq!(hidden.hidden_matches("Case Setup"), 1);
    }

    #[test]
    fn test_uix_37_search_hides_sections_without_a_match() {
        let view = PanelView {
            query: "expansion".into(),
            show_advanced: false,
        };
        assert!(view.section_shown("Mesh Workspace", "Boundary layers"));
        assert!(!view.section_shown("Mesh Workspace", "Rotor zone"));
        assert!(!view.section_shown("Mesh Workspace", "Parallel run"));
    }
}
