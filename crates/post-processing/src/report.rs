//! TOR-05-7Bqk6Wh: a plain-text report containing the case name, mesh cell count, and the
//! displayed field values — opening with the S-05 wireframe's Report Preview line
//! ("Case: plane.stl, simpleFoam, 842,114 cells.") and its run metadata.

use std::io;
use std::path::Path;

/// Everything Post-Processing is displaying when the user exports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportContent {
    pub case_name: String,
    /// The `application` entry of the case's `system/controlDict`.
    pub solver: String,
    pub cell_count: usize,
    /// e.g. "Run 3 · Converged at iteration 1,204".
    pub run_line: String,
    /// The final time directory's name, e.g. "1000".
    pub final_time: String,
    /// Whether the run this report describes is recorded as converged.
    pub converged: bool,
    /// The cut plane's description, e.g. "z = 0.5 m", if one was added.
    pub cut_plane: Option<String>,
    /// One line per field, e.g. "p: min -142.3 · max 10 · mean -66.2 Pa".
    pub field_summary: Vec<String>,
    /// The point readout line, if a point was picked.
    pub point_readout: Option<String>,
}

/// The wireframe's Report Preview opening line.
pub fn case_line(case_name: &str, solver: &str, cell_count: usize) -> String {
    ui_text::tr!(
        "post_processing.report.case_cells",
        case_name = case_name,
        solver = solver,
        cell_count = format_thousands(cell_count)
    )
}

pub fn generate_report_text(content: &ReportContent) -> String {
    let mut text = String::from(ui_text::tr!(
        "post_processing.report.orion_post_processing_report"
    ));
    text.push_str(&case_line(
        &content.case_name,
        &content.solver,
        content.cell_count,
    ));
    text.push('\n');
    text.push_str(&format!("{}\n", content.run_line));
    text.push_str(&ui_text::tr!(
        "post_processing.report.final_time_directory",
        final_time = content.final_time
    ));
    if content.converged {
        text.push_str(ui_text::tr!("post_processing.report.residuals_converged"));
    }
    match &content.cut_plane {
        Some(plane) => text.push_str(&ui_text::tr!(
            "post_processing.report.cut_plane",
            plane = plane
        )),
        None => text.push_str(ui_text::tr!("post_processing.report.cut_plane_none_added")),
    }
    text.push_str(ui_text::tr!(
        "post_processing.report.field_summary_cell_values_unweighted_mean"
    ));
    for line in &content.field_summary {
        text.push_str(&format!("  {line}\n"));
    }
    match &content.point_readout {
        Some(line) => text.push_str(&format!("{line}\n")),
        None => text.push_str(ui_text::tr!(
            "post_processing.report.point_readout_no_point_picked_on"
        )),
    }
    text
}

pub fn format_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

/// TOR-07-6iiNBJ9: appends an attached credibility record (one line per item, from
/// `numerical_trust::credibility::CredibilityRecord::report_lines`) to the report text, after a
/// blank line. The lines are passed in rather than the record itself so this crate does not
/// depend on `numerical-trust` (which depends on this crate).
pub fn append_credibility_section(report_text: &str, credibility_lines: &[String]) -> String {
    let mut text = report_text.to_string();
    if credibility_lines.is_empty() {
        return text;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push('\n');
    for line in credibility_lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

pub fn write_report(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_report_text_contains_case_name_cell_count_and_field_values() {
        let text = generate_report_text(&ReportContent {
            case_name: "plane.stl".to_string(),
            solver: "simpleFoam".to_string(),
            cell_count: 842_114,
            run_line: "Run 21 · Converged at iteration 1,204".to_string(),
            final_time: "1204".to_string(),
            converged: true,
            cut_plane: Some("z = 0.35 m".to_string()),
            field_summary: vec!["p: min -142.3 · max 10 · mean -66.2 Pa".to_string()],
            point_readout: Some(
                "Point (1.20, 0.00, 0.35) · p = -142.3 Pa · U = (18.1, 0.2, -0.4) m/s".to_string(),
            ),
        });
        assert!(text.contains("Case: plane.stl, simpleFoam, 842,114 cells.\n"));
        assert!(text.contains("Run 21 · Converged at iteration 1,204\n"));
        assert!(text.contains("Residuals converged.\n"));
        assert!(text.contains("  p: min -142.3 · max 10 · mean -66.2 Pa\n"));
        assert!(text.contains("p = -142.3 Pa · U = (18.1, 0.2, -0.4) m/s"));
    }

    /// No picked point is labelled as such — never a fabricated origin.
    #[test]
    fn test_report_without_a_picked_point_says_so() {
        let text = generate_report_text(&ReportContent::default());
        assert!(text.contains("Point readout: no point picked on the cut plane.\n"));
        assert!(!text.contains("Point ("));
    }

    #[test]
    fn test_format_thousands() {
        assert_eq!(format_thousands(842_114), "842,114");
        assert_eq!(format_thousands(5), "5");
        assert_eq!(format_thousands(1000), "1,000");
    }

    /// TOR-07-6iiNBJ9: an attached credibility record appears in full in the report text,
    /// after the case and field-value lines.
    #[test]
    fn test_tor_07_6iinbj9_report_text_includes_attached_credibility_record() {
        let base = generate_report_text(&ReportContent {
            case_name: "plane.stl".to_string(),
            solver: "simpleFoam".to_string(),
            cell_count: 842_114,
            ..Default::default()
        });
        let lines = vec![
            "Credibility record — run run-1".to_string(),
            "Mesh convergence (GCI): Done — 1.8% (Cd), verdict Pass (tolerance 3%)".to_string(),
            "Validation basis: Not Done".to_string(),
        ];
        let text = append_credibility_section(&base, &lines);
        assert!(text.starts_with(&base));
        for line in &lines {
            assert!(text.contains(line.as_str()), "missing {line}");
        }
        assert_eq!(append_credibility_section(&base, &[]), base);
    }
}
