//! MIL-01: the verification and validation report of a run or a study, in the layout of the
//! MIL-STD-3022 V&V Report template. It holds each item DoDI 5000.61 Section 3.1 lists: the
//! date and author of each activity, the application and model versions, the intended use, the
//! acceptability criteria, the activities done, the data sources with their dates, the results,
//! and the limitations, risks and assumptions. An item with no data reads `Not provided.`; no
//! item is left out. The report is Markdown, a plain text any reviewer can read.

/// What an item with no data says.
pub const NOT_PROVIDED: ui_text::Text = ui_text::text!("numerical_trust.vv_report.not_provided");

/// One activity (a run, a mesh study, a validation comparison) with when and by whom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub what: String,
    pub date: Option<String>,
    pub author: Option<String>,
}

/// A data source (a reference case, a measured data file, a case file) with its date.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSource {
    pub name: String,
    pub date: Option<String>,
}

/// Everything the report is made from. The application gathers it from the project; a field
/// with nothing to say is left empty and the report says so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VvInputs {
    /// What the report covers (`Run run-3 of the pitzDaily case`).
    pub subject: String,
    /// The date the report was made (RFC 3339 or a date).
    pub generated_on: String,
    pub activities: Vec<Activity>,
    /// `ORION v0.1.0`, `OpenFOAM v2406`, the model's names and versions.
    pub versions: Vec<String>,
    pub intended_use: Option<String>,
    pub criteria: Vec<String>,
    /// The activities in prose (`Mesh convergence study: GCI 1.2 %`).
    pub activities_done: Vec<String>,
    pub data_sources: Vec<DataSource>,
    pub results: Vec<String>,
    pub limitations: Vec<String>,
    pub risks: Vec<String>,
    pub assumptions: Vec<String>,
    /// FAA-01: the compliance claim lines (`ComplianceLink::lines`); empty for no claim.
    pub compliance: Vec<String>,
}

/// The eight items in the order of DoDI 5000.61 Section 3.1.
pub const ITEMS: [ui_text::Text; 8] = [
    ui_text::text!("numerical_trust.vv_report.date_and_author_of_each_activity"),
    ui_text::text!("numerical_trust.vv_report.application_and_model_versions"),
    ui_text::text!("numerical_trust.vv_report.intended_use"),
    ui_text::text!("numerical_trust.vv_report.acceptability_criteria"),
    ui_text::text!("numerical_trust.vv_report.activities_done"),
    ui_text::text!("numerical_trust.vv_report.data_sources_with_their_dates"),
    ui_text::text!("numerical_trust.vv_report.results"),
    ui_text::text!("numerical_trust.vv_report.limitations_risks_and_assumptions"),
];

fn bullets(lines: &[String]) -> String {
    if lines.is_empty() {
        return NOT_PROVIDED.to_string();
    }
    lines
        .iter()
        .map(|l| format!("- {}", l.trim_start_matches("- ")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn or_not_provided(text: Option<&str>) -> String {
    match text.map(str::trim) {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => NOT_PROVIDED.to_string(),
    }
}

/// The report text.
pub fn render(inputs: &VvInputs) -> String {
    let mut out = String::new();
    out.push_str(ui_text::tr!(
        "numerical_trust.vv_report.verification_and_validation_report"
    ));
    out.push_str(ui_text::tr!(
        "numerical_trust.vv_report.template_mil_std_3022_with_change"
    ));
    out.push_str(&ui_text::tr!(
        "numerical_trust.vv_report.subject_date_of_this_report",
        subject = or_not_provided(Some(&inputs.subject)),
        generated_on = or_not_provided(Some(&inputs.generated_on))
    ));

    // 1. Dates and authors.
    let rows: Vec<String> = inputs
        .activities
        .iter()
        .map(|a| {
            format!(
                "| {} | {} | {} |",
                a.what,
                or_not_provided(a.date.as_deref()),
                or_not_provided(a.author.as_deref())
            )
        })
        .collect();
    let body = if rows.is_empty() {
        NOT_PROVIDED.to_string()
    } else {
        ui_text::tr!(
            "numerical_trust.vv_report.activity_date_author",
            rows = rows.join("\n")
        )
    };
    section(&mut out, 1, &body);
    section(&mut out, 2, &bullets(&inputs.versions));
    section(
        &mut out,
        3,
        &or_not_provided(inputs.intended_use.as_deref()),
    );
    section(&mut out, 4, &bullets(&inputs.criteria));
    section(&mut out, 5, &bullets(&inputs.activities_done));
    let sources: Vec<String> = inputs
        .data_sources
        .iter()
        .map(|d| {
            ui_text::tr!(
                "numerical_trust.vv_report.date",
                d = d.name,
                str = d.date.as_deref().map_or(
                    ui_text::tr!("numerical_trust.vv_report.not_provided_2"),
                    str::trim
                )
            )
        })
        .collect();
    section(&mut out, 6, &bullets(&sources));
    section(&mut out, 7, &bullets(&inputs.results));

    // 8. Limitations, risks, and assumptions, each its own part.
    let part = |title: &str, lines: &[String]| format!("{title}:\n{}", bullets(lines));
    let body = [
        part(
            ui_text::tr!("numerical_trust.vv_report.limitations"),
            &inputs.limitations,
        ),
        part(
            ui_text::tr!("numerical_trust.vv_report.risks"),
            &inputs.risks,
        ),
        part(
            ui_text::tr!("numerical_trust.vv_report.assumptions"),
            &inputs.assumptions,
        ),
    ]
    .join("\n\n");
    section(&mut out, 8, &body);

    if !inputs.compliance.is_empty() {
        out.push_str(ui_text::tr!("numerical_trust.vv_report.compliance_claim"));
        out.push_str(&bullets(
            &inputs
                .compliance
                .iter()
                .filter(|l| !l.ends_with(':'))
                .cloned()
                .collect::<Vec<_>>(),
        ));
        out.push_str("\n\n");
    }
    out
}

fn section(out: &mut String, n: usize, body: &str) {
    out.push_str(&format!("## {n}. {}\n\n{body}\n\n", ITEMS[n - 1]));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MIL-01: an empty input still has a section for each of the eight items, each marked as
    /// not provided, and none is silently left out.
    #[test]
    fn test_mil_01_every_item_has_a_section_and_empty_ones_say_not_provided() {
        let text = render(&VvInputs::default());
        for (i, item) in ITEMS.iter().enumerate() {
            assert!(text.contains(&format!("## {}. {item}", i + 1)), "{item}");
        }
        assert!(text.matches(NOT_PROVIDED.get()).count() >= 8, "{text}");
        assert!(!text.contains("Compliance claim"));
    }

    /// MIL-01: filled items show their data, in order, with the dates of the data sources and a
    /// not-provided author where none was given.
    #[test]
    fn test_mil_01_filled_items_show_their_data() {
        let text = render(&VvInputs {
            subject: "Run run-3".into(),
            generated_on: "2026-12-17".into(),
            activities: vec![Activity {
                what: "Mesh convergence study".into(),
                date: Some("2026-12-16".into()),
                author: None,
            }],
            versions: vec!["ORION v0.1.0".into(), "OpenFOAM v2406".into()],
            intended_use: Some("Cruise drag of the baseline wing".into()),
            criteria: vec!["CD within 2 % of 0.0300: pass".into()],
            data_sources: vec![DataSource {
                name: "Celik et al. 2008".into(),
                date: Some("2008".into()),
            }],
            results: vec!["Mesh convergence (GCI): 1.2 %".into()],
            limitations: vec!["Steady RANS only".into()],
            compliance: vec![
                "Compliance claim:".into(),
                "- Regulation: 14 CFR 25.301(b)".into(),
            ],
            ..Default::default()
        });
        assert!(
            text.contains("| Mesh convergence study | 2026-12-16 | Not provided. |"),
            "{text}"
        );
        assert!(text.contains("- OpenFOAM v2406"));
        assert!(text.contains("Cruise drag of the baseline wing"));
        assert!(text.contains("Celik et al. 2008 (date: 2008)"));
        assert!(text.contains("Limitations:\n- Steady RANS only"));
        assert!(text.contains("Risks:\nNot provided."));
        assert!(text.contains("- Regulation: 14 CFR 25.301(b)"));
    }
}
