//! MIL-07: a project's handling marking — a DoD distribution statement (DoDI 5230.24, A to F),
//! the export-control warning (DoDD 5230.25), and a controlled-unclassified-information banner
//! (DoDI 5200.48), each optional. The main window shows it, and every exported report and data
//! file carries it. With nothing set, no marking text appears anywhere.
//!
//! Kept in `<project>.marking.json` beside the project file, so a command-line export of the
//! project's case (`<project>.case`) finds it too (`for_case_dir`).

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// A DoD distribution statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Distribution {
    A,
    B,
    C,
    D,
    E,
    F,
}

impl Distribution {
    pub const ALL: [Distribution; 6] = [
        Distribution::A,
        Distribution::B,
        Distribution::C,
        Distribution::D,
        Distribution::E,
        Distribution::F,
    ];

    pub fn letter(self) -> &'static str {
        match self {
            Distribution::A => "A",
            Distribution::B => "B",
            Distribution::C => "C",
            Distribution::D => "D",
            Distribution::E => "E",
            Distribution::F => "F",
        }
    }

    /// Who the statement releases the document to (B to E).
    // not-ui-text-block: legally prescribed marking wording
    fn audience(self) -> &'static str {
        match self {
            Distribution::B => "U.S. Government agencies only",
            Distribution::C => "U.S. Government agencies and their contractors",
            Distribution::D => "the Department of Defense and U.S. DoD contractors only",
            Distribution::E => "DoD Components only",
            Distribution::A | Distribution::F => "",
        }
    }

    /// Whether the statement needs a reason (B to E), a date of determination and a
    /// controlling office (B to F).
    pub fn needs_reason(self) -> bool {
        matches!(
            self,
            Distribution::B | Distribution::C | Distribution::D | Distribution::E
        )
    }

    pub fn needs_office(self) -> bool {
        self != Distribution::A
    }
}

/// The DoDD 5230.25 export-control warning.
// not-ui-text-block: legally prescribed marking wording
pub const EXPORT_CONTROL_WARNING: &str = "WARNING - This document contains technical data whose \
     export is restricted by the Arms Export Control Act (Title 22, U.S.C., Sec 2751, et seq.) or \
     the Export Administration Act of 1979 (Title 50, U.S.C., App. 2401 et seq.), as amended. \
     Violations of these export laws are subject to severe criminal penalties. Disseminate in \
     accordance with provisions of DoD Directive 5230.25.";

/// The controlled-unclassified-information banner.
pub const CUI_BANNER: &str = "CUI";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandlingMarking {
    #[serde(default)]
    pub distribution: Option<Distribution>,
    /// B to E: why the distribution is limited (e.g. "Critical Technology").
    #[serde(default)]
    pub reason: String,
    /// B to F: the date of determination, as the user writes it (e.g. "13 Dec 2026").
    #[serde(default)]
    pub date: String,
    /// B to F: the controlling DoD office.
    #[serde(default)]
    pub office: String,
    #[serde(default)]
    pub export_control: bool,
    #[serde(default)]
    pub cui: bool,
}

/// A marking field that is missing what its statement needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkingField {
    Reason,
    Date,
    Office,
}

impl HandlingMarking {
    pub fn is_empty(&self) -> bool {
        self.distribution.is_none() && !self.export_control && !self.cui
    }

    /// What the chosen statement is missing, each with the fix — shown next to its field.
    pub fn problems(&self) -> Vec<(MarkingField, String)> {
        let mut out = Vec::new();
        let Some(d) = self.distribution else {
            return out;
        };
        if d.needs_reason() && self.reason.trim().is_empty() {
            out.push((
                MarkingField::Reason,
                ui_text::tr!(
                    "project_store.marking.distribution_statement_needs_a_reason",
                    letter = d.letter()
                ),
            ));
        }
        if d.needs_office() && self.date.trim().is_empty() {
            out.push((
                MarkingField::Date,
                ui_text::tr!(
                    "project_store.marking.distribution_statement_needs_the_date_of",
                    letter = d.letter()
                ),
            ));
        }
        if d.needs_office() && self.office.trim().is_empty() {
            out.push((
                MarkingField::Office,
                ui_text::tr!(
                    "project_store.marking.distribution_statement_needs_the",
                    letter = d.letter()
                ),
            ));
        }
        out
    }

    /// The distribution statement's full text.
    // not-ui-text-block: legally prescribed marking wording
    pub fn distribution_text(&self) -> Option<String> {
        let d = self.distribution?;
        let (reason, date, office) = (self.reason.trim(), self.date.trim(), self.office.trim());
        Some(match d {
            Distribution::A => "DISTRIBUTION STATEMENT A. Approved for public release: \
                                distribution is unlimited."
                .to_string(),
            Distribution::F => format!(
                "DISTRIBUTION STATEMENT F. Further dissemination only as directed by {office} \
                 ({date}) or higher DoD authority."
            ),
            _ => format!(
                "DISTRIBUTION STATEMENT {}. Distribution authorized to {}; {reason}; {date}. \
                 Other requests for this document shall be referred to {office}.",
                d.letter(),
                d.audience()
            ),
        })
    }

    /// The one-line banner for the main window: "CUI · DISTRIBUTION STATEMENT D · EXPORT
    /// CONTROLLED"; `None` with nothing set.
    // not-ui-text-block: legally prescribed marking wording
    pub fn banner(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.cui {
            parts.push(CUI_BANNER.to_string());
        }
        if let Some(d) = self.distribution {
            parts.push(format!("DISTRIBUTION STATEMENT {}", d.letter()));
        }
        if self.export_control {
            parts.push("EXPORT CONTROLLED".to_string());
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// Every marking line a file carries, in order: the CUI banner, the distribution
    /// statement, the export-control warning. Empty with nothing set.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.cui {
            lines.push(CUI_BANNER.to_string());
        }
        if let Some(text) = self.distribution_text() {
            lines.push(text);
        }
        if self.export_control {
            lines.push(EXPORT_CONTROL_WARNING.to_string());
        }
        lines
    }

    /// `text` with the marking at its top and (the CUI banner, as the rules ask) its bottom,
    /// each line after `comment` (`"# "` for CSV and TOML, `""` for a plain-text report).
    /// Unchanged with nothing set.
    pub fn mark_text(&self, text: &str, comment: &str) -> String {
        if self.is_empty() {
            return text.to_string();
        }
        let mut out = String::new();
        for line in self.lines() {
            out.push_str(comment);
            out.push_str(&line);
            out.push('\n');
        }
        if comment.is_empty() {
            out.push('\n');
        }
        out.push_str(text);
        if !text.ends_with('\n') && !text.is_empty() {
            out.push('\n');
        }
        if self.cui {
            out.push_str(comment);
            out.push_str(CUI_BANNER);
            out.push('\n');
        }
        out
    }

    /// One marking for a file made from several projects' cases (a polar): the CUI banner and
    /// export-control warning when any case has them. Cases with different distribution
    /// statements cannot share one file — the error says so and what to do.
    pub fn combine(markings: &[HandlingMarking]) -> Result<HandlingMarking, String> {
        let mut out = HandlingMarking::default();
        let mut statement: Option<&HandlingMarking> = None;
        for m in markings {
            out.cui |= m.cui;
            out.export_control |= m.export_control;
            if m.distribution.is_none() {
                continue;
            }
            match statement {
                None => statement = Some(m),
                Some(first) if first.distribution_text() == m.distribution_text() => {}
                Some(first) => {
                    return Err(ui_text::tr!(
                        "project_store.marking.the_cases_carry_different_distribution",
                        letter = first.distribution.map_or("", Distribution::letter),
                        letter2 = m.distribution.map_or("", Distribution::letter)
                    ))
                }
            }
        }
        if let Some(m) = statement {
            out.distribution = m.distribution;
            out.reason = m.reason.clone();
            out.date = m.date.clone();
            out.office = m.office.clone();
        }
        Ok(out)
    }

    pub fn path(project_dir: &Path, project_name: &str) -> PathBuf {
        project_dir.join(format!("{project_name}.marking.json"))
    }

    /// The project's marking; none when it has no marking file.
    pub fn load(project_dir: &Path, project_name: &str) -> io::Result<Self> {
        let path = Self::path(project_dir, project_name);
        if !path.exists() {
            return Ok(Self::default());
        }
        crate::atomic_write::load_json(&path)
    }

    /// Saves the marking; with nothing set the file is removed, so no marking is left behind.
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

    /// The marking of the project whose case folder is `case_dir` (`<dir>/<name>.case`);
    /// none for a case folder outside a project.
    pub fn for_case_dir(case_dir: &Path) -> io::Result<Self> {
        let Some(name) = case_dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".case"))
        else {
            return Ok(Self::default());
        };
        match case_dir.parent() {
            Some(dir) => Self::load(dir, name),
            None => Ok(Self::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d_with_export() -> HandlingMarking {
        HandlingMarking {
            distribution: Some(Distribution::D),
            reason: "Critical Technology".to_string(),
            date: "13 Dec 2026".to_string(),
            office: "AFRL/RQ".to_string(),
            export_control: true,
            cui: false,
        }
    }

    #[test]
    fn test_mil_07_statement_d_and_export_warning_text() {
        let m = d_with_export();
        assert!(m.problems().is_empty());
        let lines = m.lines();
        assert_eq!(
            lines[0],
            "DISTRIBUTION STATEMENT D. Distribution authorized to the Department of Defense and \
             U.S. DoD contractors only; Critical Technology; 13 Dec 2026. Other requests for \
             this document shall be referred to AFRL/RQ."
        );
        assert_eq!(lines[1], EXPORT_CONTROL_WARNING);
        assert_eq!(
            m.banner().unwrap(),
            "DISTRIBUTION STATEMENT D · EXPORT CONTROLLED"
        );
    }

    #[test]
    fn test_mil_07_no_marking_adds_nothing() {
        let m = HandlingMarking::default();
        assert!(m.lines().is_empty());
        assert!(m.banner().is_none());
        assert_eq!(m.mark_text("a,b\n1,2\n", "# "), "a,b\n1,2\n");
    }

    #[test]
    fn test_mil_07_mark_text_puts_cui_top_and_bottom() {
        let mut m = d_with_export();
        m.cui = true;
        let text = m.mark_text("x,y\n", "# ");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "# CUI");
        assert!(lines[1].starts_with("# DISTRIBUTION STATEMENT D."));
        assert!(lines[2].starts_with("# WARNING - This document"));
        assert_eq!(lines[3], "x,y");
        assert_eq!(lines[4], "# CUI");
    }

    #[test]
    fn test_mil_07_missing_fields_are_named() {
        let m = HandlingMarking {
            distribution: Some(Distribution::B),
            ..Default::default()
        };
        let fields: Vec<MarkingField> = m.problems().into_iter().map(|(f, _)| f).collect();
        assert_eq!(
            fields,
            vec![
                MarkingField::Reason,
                MarkingField::Date,
                MarkingField::Office
            ]
        );
        let a = HandlingMarking {
            distribution: Some(Distribution::A),
            ..Default::default()
        };
        assert!(a.problems().is_empty());
    }

    #[test]
    fn test_mil_07_saved_beside_the_project_and_found_from_its_case() {
        let dir = std::env::temp_dir().join(format!("orion-marking-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Wing.case")).unwrap();
        d_with_export().save(&dir, "Wing").unwrap();
        assert_eq!(
            HandlingMarking::for_case_dir(&dir.join("Wing.case")).unwrap(),
            d_with_export()
        );
        assert!(HandlingMarking::for_case_dir(&dir.join("other"))
            .unwrap()
            .is_empty());
        HandlingMarking::default().save(&dir, "Wing").unwrap();
        assert!(!HandlingMarking::path(&dir, "Wing").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_mil_07_combine_keeps_every_marking_and_refuses_mixed_statements() {
        let d = d_with_export();
        let cui = HandlingMarking {
            cui: true,
            ..Default::default()
        };
        let both = HandlingMarking::combine(&[d.clone(), cui, HandlingMarking::default()]).unwrap();
        assert!(both.cui && both.export_control);
        assert_eq!(both.distribution_text(), d.distribution_text());
        let a = HandlingMarking {
            distribution: Some(Distribution::A),
            ..Default::default()
        };
        let err = HandlingMarking::combine(&[d, a]).unwrap_err();
        assert!(err.contains("(D and A)"), "{err}");
    }
}
