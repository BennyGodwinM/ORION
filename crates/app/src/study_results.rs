//! PHY-32: a study's results, read from its case folders (`<project name>.study/case-NNN/`).
//!
//! Each case contributes its parameter values (from its `study_case.json`) and the last
//! complete row of its force-coefficient output (`forceCoeffs.dat` or `coefficient.dat`), with
//! every column the file's own `# Time …` header names. The numbers are kept as the text the
//! solver wrote, so the table, the CSV export and the plotted values are the file's values
//! exactly (a plotted value is that text parsed as a 64-bit float). A case that has not run, or
//! whose output cannot be read, keeps a row saying why.

use std::collections::BTreeMap;
use std::path::Path;

use study::parameters::format_number;

/// The last complete data row of a coefficient file, by column.
#[derive(Clone, Debug, PartialEq)]
pub struct Coefficients {
    /// The coefficient file's name (`coefficient.dat`, `forceCoeffs.dat`).
    pub file_name: String,
    /// The row's time (a steady run's iteration) as written.
    pub time: String,
    /// Every coefficient column after the time, in the file's order: name, text as written,
    /// and that text's value.
    pub values: Vec<(String, String, f64)>,
}

impl Coefficients {
    pub fn get(&self, name: &str) -> Option<f64> {
        self.values
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, _, v)| *v)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, t, _)| t.as_str())
    }
}

/// One study case's row.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseResult {
    /// The case folder's name (`case-001`).
    pub folder: String,
    /// The case's settings label (`alpha = 4, flap = 20`).
    pub label: String,
    pub parameters: BTreeMap<String, f64>,
    /// The coefficients, or why there are none (naming the next action).
    pub outcome: Result<Coefficients, String>,
    /// PHY-34: the Case Setup digest the case was made from (none in older studies).
    pub case_setup: Option<String>,
}

/// Every case of a study.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudyResults {
    pub cases: Vec<CaseResult>,
    /// Every parameter any case records, sorted by name.
    pub parameter_names: Vec<String>,
    /// Every coefficient column any case's file has, in first-seen order.
    pub coefficient_names: Vec<String>,
    /// PHY-34: the digest of the case Case Setup has written now (`None`: unknown, no case).
    pub current_case_setup: Option<String>,
    /// NUM-09 / MIL-12: each case's numerical uncertainty per coefficient, keyed by case folder
    /// and coefficient name. A coefficient with no entry (or no estimated part) reads
    /// `unquantified`.
    pub uncertainties:
        BTreeMap<(String, String), numerical_trust::uncertainty::NumericalUncertainty>,
}

/// The history of the coefficient `name` in a case's force-coefficient samples; `None` for a
/// column the samples do not carry.
fn history_of(
    samples: &[run_control::force_coeffs::ForceCoeffSample],
    name: &str,
) -> Option<Vec<f64>> {
    let pick: fn(&run_control::force_coeffs::ForceCoeffSample) -> f64 = match name {
        "Cd" => |s| s.cd,
        "Cl" => |s| s.cl,
        "Cm" | "CmPitch" => |s| s.cm,
        _ => return None,
    };
    Some(samples.iter().map(pick).collect())
}

impl StudyResults {
    /// NUM-09: adds the mesh part of each coefficient's numerical uncertainty from a completed
    /// mesh convergence study (the fine-mesh GCI of the same-named quantity, scaled by the
    /// case's value), then the combined value follows from `uncertainty_text`.
    pub fn apply_mesh_study(&mut self, study: &numerical_trust::study::ConvergenceStudy) {
        for case in &self.cases {
            let Ok(c) = &case.outcome else { continue };
            for (name, _, value) in &c.values {
                let label = match name.as_str() {
                    "Cd" | "Cl" | "Cm" => name.as_str(),
                    // not-ui-text: coefficient column name
                    "CmPitch" => "Cm",
                    _ => continue,
                };
                let Some(r) = study.results.iter().find(|r| r.quantity.label() == label) else {
                    continue;
                };
                let entry = self
                    .uncertainties
                    .entry((case.folder.clone(), name.clone()))
                    .or_insert_with(|| numerical_trust::uncertainty::NumericalUncertainty {
                        value: *value,
                        ..Default::default()
                    });
                *entry = entry.with_mesh_gci(r.gci.gci_fine21);
            }
        }
    }

    /// The text of the uncertainty cell: the combined numerical uncertainty, or `unquantified`.
    pub fn uncertainty_text(&self, folder: &str, coefficient: &str) -> String {
        self.uncertainties
            .get(&(folder.to_string(), coefficient.to_string()))
            .and_then(|u| u.combined())
            .map_or_else(
                || UNQUANTIFIED.to_string(),
                numerical_trust::uncertainty::number,
            )
    }

    /// How many cases have coefficients.
    pub fn with_results(&self) -> usize {
        self.cases.iter().filter(|c| c.outcome.is_ok()).count()
    }

    /// PHY-34: the folders of the cases (with a readable record) not made from the current
    /// Case Setup. Empty when the current Case Setup is unknown.
    pub fn out_of_date(&self) -> Vec<&str> {
        let Some(current) = &self.current_case_setup else {
            return Vec::new();
        };
        self.cases
            .iter()
            .filter(|c| !c.label.is_empty() || !c.parameters.is_empty())
            .filter(|c| c.case_setup.as_ref() != Some(current))
            .map(|c| c.folder.as_str())
            .collect()
    }

    /// The parameters whose value differs between cases, in name order.
    pub fn varied_parameters(&self) -> Vec<String> {
        self.parameter_names
            .iter()
            .filter(|p| {
                let values: Vec<_> = self.cases.iter().map(|c| c.parameters.get(*p)).collect();
                values.windows(2).any(|w| w[0] != w[1])
            })
            .cloned()
            .collect()
    }
}

/// The last complete row of a coefficient file's text and the names its header gives. A final
/// line without a newline may still be mid-write, so it is never read. `None` when there is no
/// `# Time …` header or no complete row that has a number for every column.
pub fn last_row(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let complete = &text[..text.rfind('\n').map(|i| i + 1).unwrap_or(0)];
    let mut names: Option<Vec<String>> = None;
    let mut last: Option<Vec<String>> = None;
    for line in complete.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let header: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
            // not-ui-text: coefficient file header word
            if header.first().map(String::as_str) == Some("Time") {
                names = Some(header);
                last = None;
            }
            continue;
        }
        let Some(n) = &names else { continue };
        let cols: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        if cols.len() == n.len() && cols.iter().all(|c| c.parse::<f64>().is_ok()) {
            last = Some(cols);
        }
    }
    Some((names?, last?))
}

/// The coefficients of one case folder, or why there are none.
pub fn read_case_coefficients(case_dir: &Path) -> Result<Coefficients, String> {
    let file = run_control::force_coeffs::find_force_coeffs_file(case_dir)
        .ok_or_else(|| ui_text::tr!("study_results.not_run_yet_there_is_no").to_string())?;
    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = std::fs::read_to_string(&file).map_err(|e| {
        ui_text::tr!(
            "study_results.could_not_be_read_close_any",
            file_name = file_name,
            e = e
        )
    })?;
    let (names, row) = last_row(&text).ok_or_else(|| {
        ui_text::tr!(
            "study_results.has_no_complete_data_row_yet",
            file_name = file_name
        )
    })?;
    let mut cols = names.into_iter().zip(row);
    let (_, time) = cols.next().expect("a header starts with Time");
    Ok(Coefficients {
        file_name,
        time,
        values: cols
            .map(|(n, t)| {
                let v = t.parse().expect("checked by last_row");
                (n, t, v)
            })
            .collect(),
    })
}

/// Whether `name` is a study case folder name (`case-` and digits).
fn is_case_folder(name: &str) -> bool {
    name.strip_prefix("case-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Reads every case of the study in `study_dir`, in folder order. The error names the problem
/// and the next action, and no path.
pub fn read_study(study_dir: &Path) -> Result<StudyResults, String> {
    let entries = std::fs::read_dir(study_dir)
        .map_err(|e| ui_text::tr!("study_results.the_study_folder_could_not_be", e = e))?;
    let mut folders: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_case_folder(n))
        .collect();
    folders.sort();
    let mut results = StudyResults::default();
    let mut parameter_names = std::collections::BTreeSet::new();
    for folder in folders {
        let dir = study_dir.join(&folder);
        let record = std::fs::read(dir.join(crate::study_run::CASE_RECORD))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        let case_setup = record.as_ref().and_then(crate::study_run::record_digest);
        let (label, parameters, record_ok) = match &record {
            Some(r) => (
                r.get("label")
                    .and_then(|l| l.as_str())
                    .unwrap_or_default()
                    .to_string(),
                r.get("parameters")
                    .and_then(|p| serde_json::from_value::<BTreeMap<String, f64>>(p.clone()).ok())
                    .unwrap_or_default(),
                true,
            ),
            None => (String::new(), BTreeMap::new(), false),
        };
        parameter_names.extend(parameters.keys().cloned());
        let outcome = if record_ok {
            read_case_coefficients(&dir)
        } else {
            Err(ui_text::tr!(
                "study_results.is_missing_or_damaged_so_this",
                study_run = crate::study_run::CASE_RECORD
            ))
        };
        if let Ok(c) = &outcome {
            for (n, _, _) in &c.values {
                if !results.coefficient_names.contains(n) {
                    results.coefficient_names.push(n.clone());
                }
            }
            // NUM-09: the iterative part of each coefficient's uncertainty, from the case's own
            // force-coefficient history.
            let samples = run_control::force_coeffs::find_force_coeffs_file(&dir)
                .and_then(|f| run_control::force_coeffs::read_force_coeffs_samples(&f));
            if let Some(samples) = samples {
                for (n, _, v) in &c.values {
                    if let Some(h) = history_of(&samples, n) {
                        let u = numerical_trust::uncertainty::NumericalUncertainty {
                            value: *v,
                            ..Default::default()
                        }
                        .with_history(&h);
                        if u.iteration.is_some() {
                            results.uncertainties.insert((folder.clone(), n.clone()), u);
                        }
                    }
                }
            }
        }
        results.cases.push(CaseResult {
            folder,
            label,
            parameters,
            outcome,
            case_setup,
        });
    }
    results.parameter_names = parameter_names.into_iter().collect();
    Ok(results)
}

/// PST-15: a column of the results table to sort by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    /// The case folder (`case-001` …), the order the cases were made in.
    #[default]
    Case,
    Settings,
    Parameter(String),
    Time,
    Coefficient(String),
}

/// PST-15: the order to show `results.cases` in, sorted by `key` (numbers by value, text by
/// text), ties kept in case order. A case without the value (no results yet, no such
/// parameter) goes last in either direction.
pub fn sorted_order(results: &StudyResults, key: &SortKey, ascending: bool) -> Vec<usize> {
    use std::cmp::Ordering;
    enum V<'a> {
        Num(f64),
        Text(&'a str),
    }
    fn value<'c>(c: &'c CaseResult, key: &SortKey) -> Option<V<'c>> {
        match key {
            SortKey::Case => Some(V::Text(c.folder.as_str())),
            SortKey::Settings => Some(V::Text(c.label.as_str())),
            SortKey::Parameter(p) => c.parameters.get(p).map(|v| V::Num(*v)),
            SortKey::Time => c
                .outcome
                .as_ref()
                .ok()
                .and_then(|o| o.time.parse::<f64>().ok())
                .map(V::Num),
            SortKey::Coefficient(n) => c.outcome.as_ref().ok().and_then(|o| o.get(n)).map(V::Num),
        }
    }
    let mut order: Vec<usize> = (0..results.cases.len()).collect();
    order.sort_by(
        |&a, &b| match (value(&results.cases[a], key), value(&results.cases[b], key)) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(x), Some(y)) => {
                let o = match (x, y) {
                    (V::Num(x), V::Num(y)) => x.total_cmp(&y),
                    (V::Text(x), V::Text(y)) => x.cmp(y),
                    (V::Num(_), V::Text(_)) => Ordering::Less,
                    (V::Text(_), V::Num(_)) => Ordering::Greater,
                };
                if ascending {
                    o
                } else {
                    o.reverse()
                }
            }
        },
    );
    order
}

/// Quotes a CSV field when it needs it.
pub(crate) fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// MIL-12: the suffix of the column that follows each coefficient's own column group.
// not-ui-text: CSV column suffix
pub const UNCERTAINTY_SUFFIX: &str = " uncertainty";

/// MIL-12: the suffix of the column that holds a coefficient's comparison error with measured
/// data (NUM-12), `CFD - measured` at the case's value of the compared parameter.
// not-ui-text: CSV column suffix
pub const COMPARISON_SUFFIX: &str = " comparison error";

/// MIL-12: the measured data a table export compares with, and the study parameter it is
/// compared along (the one the measured file's column is named after).
pub struct MeasuredCompare<'a> {
    pub table: &'a crate::measured_data::MeasuredTable,
    pub x_param: &'a str,
}

/// MIL-12: what a coefficient with no numerical-uncertainty estimate reads (never blank).
pub const UNQUANTIFIED: &str = "unquantified";

/// The results table as CSV: `case,settings,<parameters>,time,<coefficients>,<coefficient
/// uncertainties>,status`. The coefficient and time columns are the solver's own text; a case
/// without results has empty coefficient cells and its reason in `status`. MIL-12: every
/// coefficient has an `<name> uncertainty` column, which reads `unquantified` the combined numerical
/// uncertainty (NUM-09: mesh, iteration, time step) of the case's value, or `unquantified`
/// when no part was estimated.
pub fn results_csv(results: &StudyResults) -> String {
    results_csv_with(results, None)
}

/// `results_csv`, and with measured data (NUM-12) one `<coefficient> comparison error` column
/// after the uncertainty columns for each coefficient the measured file has a column for: the
/// case's value minus the measured value at the case's parameter, empty where the case lies
/// outside the measured range.
pub fn results_csv_with(results: &StudyResults, compare: Option<&MeasuredCompare<'_>>) -> String {
    let compared: Vec<&String> = match compare {
        Some(c) => results
            .coefficient_names
            .iter()
            .filter(|n| {
                c.table
                    .columns
                    .iter()
                    .any(|col| col.eq_ignore_ascii_case(n))
            })
            .collect(),
        None => Vec::new(),
    };
    let mut header = vec!["case".to_string(), "settings".to_string()];
    header.extend(results.parameter_names.iter().cloned());
    header.push("time".into());
    header.extend(results.coefficient_names.iter().cloned());
    header.extend(
        results
            .coefficient_names
            .iter()
            .map(|c| format!("{c}{UNCERTAINTY_SUFFIX}")),
    );
    header.extend(compared.iter().map(|c| format!("{c}{COMPARISON_SUFFIX}")));
    header.push("status".into());
    let mut out = header
        .iter()
        .map(|h| csv_field(h))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    for case in &results.cases {
        let mut row = vec![case.folder.clone(), case.label.clone()];
        row.extend(results.parameter_names.iter().map(|p| {
            case.parameters
                .get(p)
                .map_or(String::new(), |v| format_number(*v))
        }));
        match &case.outcome {
            Ok(c) => {
                row.push(c.time.clone());
                row.extend(
                    results
                        .coefficient_names
                        .iter()
                        .map(|n| c.text(n).unwrap_or_default().to_string()),
                );
                // A coefficient the case's file lacks has no value to quantify.
                row.extend(results.coefficient_names.iter().map(|n| {
                    if c.text(n).is_some() {
                        results.uncertainty_text(&case.folder, n)
                    } else {
                        String::new()
                    }
                }));
                row.extend(compared.iter().map(|n| {
                    let (Some(cmp), Some(cfd), Some(x)) = (
                        compare,
                        c.get(n),
                        compare.and_then(|m| case.parameters.get(m.x_param)),
                    ) else {
                        return String::new();
                    };
                    cmp.table
                        .comparison_error(cmp.x_param, n, *x, cfd)
                        .map(format_number)
                        .unwrap_or_default()
                }));
                row.push("ok".into());
            }
            Err(e) => {
                row.push(String::new());
                row.extend(results.coefficient_names.iter().map(|_| String::new()));
                row.extend(results.coefficient_names.iter().map(|_| String::new()));
                row.extend(compared.iter().map(|_| String::new()));
                row.push(e.clone());
            }
        }
        out.push_str(
            &row.iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

/// One plotted line: the cases that share every other varied parameter's value.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    /// The other parameters' values (`flap = 20`), or `all cases` when nothing else varies.
    pub name: String,
    /// `[x, y]`, sorted by x.
    pub points: Vec<[f64; 2]>,
}

/// `y` (a coefficient) against `x` (a parameter), one series per combination of the other
/// varied parameters. Cases without results, or without `x` or `y`, are left out.
pub fn series(results: &StudyResults, x: &str, y: &str) -> Vec<Series> {
    let others: Vec<String> = results
        .varied_parameters()
        .into_iter()
        .filter(|p| p != x)
        .collect();
    let mut groups: Vec<Series> = Vec::new();
    for case in &results.cases {
        let Ok(c) = &case.outcome else { continue };
        let (Some(xv), Some(yv)) = (case.parameters.get(x), c.get(y)) else {
            continue;
        };
        let name = if others.is_empty() {
            ui_text::tr!("study_results.all_cases").to_string()
        } else {
            others
                .iter()
                .map(|p| {
                    let v = case
                        .parameters
                        .get(p)
                        .map_or("?".to_string(), |v| format_number(*v));
                    format!("{p} = {v}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        match groups.iter_mut().find(|g| g.name == name) {
            Some(g) => g.points.push([*xv, yv]),
            None => groups.push(Series {
                name,
                points: vec![[*xv, yv]],
            }),
        }
    }
    for g in &mut groups {
        g.points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    groups
}

/// A temporary folder removed on drop (tests only).
#[cfg(test)]
pub(crate) struct TestDir(std::path::PathBuf);

#[cfg(test)]
impl TestDir {
    pub(crate) fn new() -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "orion-study-results-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// PST-15: a 24-case study sorted by lift is in lift order (ties in case order), reversed
    /// for descending; a case without results goes last both ways; parameters sort by value
    /// (10 after 9, not as text).
    #[test]
    fn test_pst_15_sorting_24_cases_by_lift() {
        let mut results = StudyResults::default();
        for i in 0..24usize {
            let cl = ((i * 7) % 24) as f64 * 0.05 - 0.3; // a shuffled, distinct lift per case
            results.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: format!("alpha = {i}"),
                parameters: BTreeMap::from([("alpha".to_string(), i as f64)]),
                outcome: Ok(Coefficients {
                    file_name: "forceCoeffs.dat".into(),
                    time: "500".into(),
                    values: vec![("Cl".into(), format!("{cl}"), cl)],
                }),
                case_setup: None,
            });
        }
        results.cases.push(CaseResult {
            folder: "case-025".into(),
            label: "alpha = 24".into(),
            parameters: BTreeMap::from([("alpha".to_string(), 24.0)]),
            outcome: Err("Not run yet".into()),
            case_setup: None,
        });
        let cl = |i: usize| {
            results.cases[i]
                .outcome
                .as_ref()
                .ok()
                .and_then(|c| c.get("Cl"))
        };
        let up = sorted_order(&results, &SortKey::Coefficient("Cl".into()), true);
        assert_eq!(up.len(), 25);
        assert_eq!(*up.last().unwrap(), 24, "no results: last");
        for w in up[..24].windows(2) {
            assert!(cl(w[0]).unwrap() < cl(w[1]).unwrap());
        }
        let down = sorted_order(&results, &SortKey::Coefficient("Cl".into()), false);
        assert_eq!(*down.last().unwrap(), 24, "no results: last");
        for w in down[..24].windows(2) {
            assert!(cl(w[0]).unwrap() > cl(w[1]).unwrap());
        }
        let by_alpha = sorted_order(&results, &SortKey::Parameter("alpha".into()), true);
        assert_eq!(by_alpha, (0..25).collect::<Vec<_>>());
        let by_case = sorted_order(&results, &SortKey::Case, false);
        assert_eq!(by_case[0], 24);
    }

    const ESI_HEADER: &str = "# Force coefficients\n# dragDir : (1 0 0)\n\
        # Time    \tCd\tCd(f)\tCd(r)\tCl\tCl(f)\tCl(r)\tCmPitch\tCmRoll\tCmYaw\tCs\tCs(f)\tCs(r)\n";

    fn esi_row(t: u32, cd: &str, cl: &str, roll: &str) -> String {
        format!("{t}\t{cd}\t0\t0\t{cl}\t0\t0\t-0.05\t{roll}\t0\t0\t0\t0\n")
    }

    fn write_case(study: &Path, n: usize, params: &[(&str, f64)], coeffs: Option<String>) {
        let dir = study.join(format!("case-{n:03}"));
        std::fs::create_dir_all(&dir).unwrap();
        let params: BTreeMap<String, f64> =
            params.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let label = params
            .iter()
            .map(|(k, v)| format!("{k} = {}", format_number(*v)))
            .collect::<Vec<_>>()
            .join(", ");
        std::fs::write(
            dir.join(crate::study_run::CASE_RECORD),
            serde_json::to_vec_pretty(&serde_json::json!({
                "case": n, "folder": format!("case-{n:03}"), "label": label,
                "parameters": params,
            }))
            .unwrap(),
        )
        .unwrap();
        if let Some(text) = coeffs {
            let out = dir.join("postProcessing/forceCoeffs1/0");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("coefficient.dat"), text).unwrap();
        }
    }

    /// PHY-32: a 24-case study (alpha x flap) reads back as 24 rows; every table value and every
    /// plotted value is the last row of that case's coefficient file, exactly (the text as
    /// written, and that text parsed); the CSV has one line per case with those texts; the
    /// plot gives CL against alpha with one line per flap setting, and rolling moment against
    /// flap with one line per alpha.
    #[test]
    fn test_phy_32_results_equal_each_case_output_exactly() {
        let tmp = TestDir::new();
        let study = tmp.path().join("wing.study");
        let alphas = [-2.0, 0.0, 2.0, 4.0, 6.0, 8.0];
        let flaps = [0.0, 10.0, 20.0, 30.0];
        let mut expected = Vec::new();
        let mut n = 0;
        for a in alphas {
            for f in flaps {
                n += 1;
                // Awkward texts: exponents, many digits, a leading '+'.
                let cl = format!("{:.17e}", 0.1 + 0.11 * a + 0.004 * f + n as f64 * 1e-13);
                let cd = format!("{}", 0.0213 + 1e-4 * a * a + n as f64 * 1.0e-15);
                let roll = format!("{:+.9}", 0.001 * f - 1e-4 * a);
                let mut text = ESI_HEADER.to_string();
                text.push_str(&esi_row(1, "9", "9", "9"));
                text.push_str(&esi_row(500, &cd, &cl, &roll));
                text.push_str("501\t0.1\t0"); // cut-off final line: never read
                write_case(&study, n, &[("alpha", a), ("flap", f)], Some(text));
                expected.push((a, f, cl, cd, roll));
            }
        }
        let results = read_study(&study).unwrap();
        assert_eq!(results.cases.len(), 24);
        assert_eq!(results.with_results(), 24);
        assert_eq!(results.parameter_names, ["alpha", "flap"]);
        assert_eq!(results.varied_parameters(), ["alpha", "flap"]);
        assert_eq!(results.coefficient_names[0], "Cd");
        assert!(results.coefficient_names.iter().any(|i| i == "CmRoll"));
        for (case, (a, f, cl, cd, roll)) in results.cases.iter().zip(&expected) {
            let c = case.outcome.as_ref().unwrap();
            assert_eq!(case.parameters["alpha"], *a);
            assert_eq!(case.parameters["flap"], *f);
            assert_eq!(c.time, "500");
            assert_eq!(c.text("Cl"), Some(cl.as_str()));
            assert_eq!(c.text("Cd"), Some(cd.as_str()));
            assert_eq!(c.text("CmRoll"), Some(roll.as_str()));
            assert_eq!(c.get("Cl"), Some(cl.parse::<f64>().unwrap()));
        }
        let csv = results_csv(&results);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 25);
        assert!(lines[0].starts_with("case,settings,alpha,flap,time,Cd,"));
        assert!(lines[0].ends_with(",status"));
        for (line, (_, _, cl, cd, roll)) in lines[1..].iter().zip(&expected) {
            assert!(line.contains(&format!(",500,{cd},")), "{line}");
            assert!(line.contains(&format!(",{cl},")), "{line}");
            assert!(line.contains(&format!(",{roll},")), "{line}");
            assert!(line.ends_with(",ok"));
        }
        let lift = series(&results, "alpha", "Cl");
        assert_eq!(lift.len(), 4);
        assert_eq!(lift[0].name, "flap = 0");
        assert_eq!(lift[0].points.len(), 6);
        assert!(lift[0].points.windows(2).all(|w| w[0][0] < w[1][0]));
        for s in &lift {
            for p in &s.points {
                let (_, _, cl, _, _) = expected
                    .iter()
                    .find(|(a, f, ..)| {
                        *a == p[0] && s.name == format!("flap = {}", format_number(*f))
                    })
                    .unwrap();
                assert_eq!(p[1], cl.parse::<f64>().unwrap());
            }
        }
        let roll = series(&results, "flap", "CmRoll");
        assert_eq!(roll.len(), 6);
        assert_eq!(roll[0].name, "alpha = -2");
        assert_eq!(roll[0].points.len(), 4);
    }

    /// PHY-32: a case that has not run, and one whose record is missing, keep rows that say why
    /// (and the next action); a non-case folder is ignored; nothing else varies, so the plot
    /// has one series.
    #[test]
    fn test_phy_32_cases_without_results_say_why() {
        let tmp = TestDir::new();
        let study = tmp.path().join("s.study");
        let text = format!("{ESI_HEADER}{}", esi_row(10, "0.02", "0.5", "0"));
        write_case(&study, 1, &[("alpha", 0.0)], Some(text));
        write_case(&study, 2, &[("alpha", 4.0)], None);
        std::fs::create_dir_all(study.join("case-003")).unwrap();
        std::fs::create_dir_all(study.join("notes")).unwrap();
        let results = read_study(&study).unwrap();
        assert_eq!(results.cases.len(), 3);
        assert_eq!(results.with_results(), 1);
        let not_run = results.cases[1].outcome.as_ref().unwrap_err();
        assert!(not_run.starts_with("Not run yet"), "{not_run}");
        assert!(not_run.contains("Refresh"));
        assert!(results.cases[2]
            .outcome
            .as_ref()
            .unwrap_err()
            .contains("study_case.json"));
        let csv = results_csv(&results);
        assert!(csv.lines().nth(2).unwrap().contains("Not run yet"));
        let s = series(&results, "alpha", "Cl");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "all cases");
        assert_eq!(s[0].points, vec![[0.0, 0.5]]);
        assert!(read_study(&tmp.path().join("missing"))
            .unwrap_err()
            .contains("Refresh"));
    }

    /// PHY-32: OpenFOAM 11's layout is read by its own header too; a row with a missing column
    /// is skipped; a file with no header gives no row.
    #[test]
    fn test_phy_32_last_row_follows_the_header() {
        let text = "# Time Cm Cd Cl Cl(f) Cl(r)\n1 0.1 0.2 0.3 0.4 0.5\n2 0.1 0.2\n";
        let (names, row) = last_row(text).unwrap();
        assert_eq!(names, ["Time", "Cm", "Cd", "Cl", "Cl(f)", "Cl(r)"]);
        assert_eq!(row[0], "1");
        assert!(last_row("1 2 3\n").is_none());
        assert!(last_row("# Time Cd\n").is_none());
    }

    /// NUM-09 / MIL-12: a case's coefficient columns get the combined numerical uncertainty —
    /// the iterative part from its own history, and the mesh part from a completed mesh study —
    /// and a coefficient with no estimate still reads `unquantified`.
    #[test]
    fn test_num_09_study_table_carries_combined_uncertainty() {
        let tmp = TestDir::new();
        let study = tmp.path().join("wing.study");
        // 300 rows: Cd drifts by 1e-4 per row; Cl is constant.
        let mut text = String::from(ESI_HEADER);
        for t in 1..=300u32 {
            text.push_str(&esi_row(
                t,
                &format!("{:.6}", 0.4 + 1e-4 * t as f64),
                "0.5",
                "0",
            ));
        }
        write_case(&study, 1, &[("alpha", 2.0)], Some(text));
        write_case(
            &study,
            2,
            &[("alpha", 4.0)],
            Some(format!("{ESI_HEADER}{}", esi_row(1, "0.4", "0.5", "0"))),
        );
        let mut results = read_study(&study).unwrap();
        let cd = |r: &StudyResults, f: &str| r.uncertainty_text(f, "Cd");
        let drift = cd(&results, "case-001");
        assert_ne!(drift, UNQUANTIFIED, "{drift}");
        assert!(drift.parse::<f64>().unwrap() > 0.0);
        // The one-row case has no history to estimate from.
        assert_eq!(cd(&results, "case-002"), UNQUANTIFIED);

        // A mesh study with a known GCI adds the mesh part: u = sqrt(u_mesh^2 + u_iter^2).
        let gci = numerical_trust::gci::compute_gci(
            &numerical_trust::gci::GciInput {
                cell_counts: [800_000, 100_000, 12_500],
                values: [0.4300, 0.4350, 0.4500],
                dimension: 3,
            },
            numerical_trust::gci::SAFETY_FACTOR_THREE_GRID,
        )
        .unwrap();
        let mut ms = numerical_trust::study::ConvergenceStudy::new(
            1,
            Path::new("case"),
            [PathBuf::new(), PathBuf::new(), PathBuf::new()],
            numerical_trust::study::RefinementRatio::Two,
            vec![numerical_trust::study::OutputQuantity::Cd],
            5.0,
        );
        ms.results.push(numerical_trust::study::QuantityResult {
            quantity: numerical_trust::study::OutputQuantity::Cd,
            gci,
            verdict: numerical_trust::verdict::Verdict {
                pass: true,
                gci_percent: gci.gci_fine21 * 100.0,
                tolerance_percent: 5.0,
            },
            asymptotic: numerical_trust::verdict::AsymptoticCheck {
                pass: true,
                ratio: gci.asymptotic_ratio,
                band: 0.1,
            },
        });
        results.apply_mesh_study(&ms);
        let u = results.uncertainties[&("case-002".to_string(), "Cd".to_string())];
        let expected = 0.4 * gci.gci_fine21;
        assert!((u.mesh.unwrap() - expected).abs() < 1e-12);
        let csv = results_csv(&results);
        let shown: f64 = results.uncertainty_text("case-002", "Cd").parse().unwrap();
        assert!(
            (shown - expected).abs() / expected < 0.01,
            "{shown} vs {expected}"
        );
        assert!(
            csv.contains(&results.uncertainty_text("case-002", "Cd")),
            "{csv}"
        );
        // Cl has no mesh study result: still unquantified for the one-row case.
        assert_eq!(results.uncertainty_text("case-002", "Cl"), UNQUANTIFIED);
    }
}
