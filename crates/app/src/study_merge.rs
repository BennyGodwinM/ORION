//! INT-13: merge two studies' results tables (the CSV that Study results exports, see
//! `study_results::results_csv`) into one table with no duplicate rows.
//!
//! A table's columns are `case,settings,<parameters>,time,<coefficients>,status`; a merged table
//! puts a `study` column first, naming the table each row came from, so a merged table can be
//! merged again. Parameters and coefficients are the union of both tables' columns (the first
//! table's order, then the second's new ones); a row with no value for a column has an empty
//! cell.
//!
//! Two rows are duplicates when they have the same value for every parameter of the merged
//! table (compared as numbers, so `4` and `4.0` match; a missing value only matches a missing
//! value). Of each group of duplicates one row is kept: a row with results (`status` = `ok`)
//! over one without, and otherwise the row read last (the second table's, which is taken as
//! the newer study). Rows inside one table are never duplicates of each other unless the table
//! itself repeats a setting; those are folded the same way. Cell text is kept exactly as
//! written.

use std::collections::BTreeMap;

/// One results table, read from its CSV.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub parameters: Vec<String>,
    pub coefficients: Vec<String>,
    pub rows: Vec<Row>,
}

/// One row of a results table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The study the row came from (empty when the table had no `study` column).
    pub study: String,
    pub case: String,
    pub settings: String,
    pub parameters: BTreeMap<String, String>,
    pub time: String,
    pub coefficients: BTreeMap<String, String>,
    pub status: String,
}

impl Row {
    fn has_results(&self) -> bool {
        self.status == "ok"
    }
}

/// What a merge made.
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub table: Table,
    /// How many rows were left out as duplicates.
    pub duplicates: usize,
}

/// Splits CSV text into records (RFC 4180: quoted fields may hold commas, quotes and newlines).
pub fn parse_records(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => record.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                any = false;
            }
            _ => field.push(c),
        }
    }
    if quoted {
        return Err(ui_text::tr!("study_merge.a_quoted_field_is_never_closed").into());
    }
    if any {
        record.push(field);
        records.push(record);
    }
    Ok(records)
}

/// Reads a results table from CSV text. The error names what is wrong (the caller adds which
/// file and what to do).
pub fn parse_table(text: &str) -> Result<Table, String> {
    // MIL-03 / MIL-07: an exported table starts with `# ` identity and marking lines, and a CUI
    // banner ends it; they are not rows.
    let text: String = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    let records = parse_records(&text)?;
    let Some((header, body)) = records.split_first() else {
        return Err(ui_text::tr!("study_merge.it_is_empty").into());
    };
    let offset = usize::from(header.first().map(String::as_str) == Some("study"));
    let h = &header[offset..];
    let time = h.iter().position(|c| c == "time");
    if h.len() < 4
        || h[0] != "case"
        || h[1] != "settings"
        || h.last().map(String::as_str) != Some("status")
        || time.is_none()
    {
        return Err(ui_text::tr!("study_merge.it_is_not_an_orion_study").into());
    }
    let time = time.unwrap_or_default();
    let parameters = h[2..time].to_vec();
    let coefficients = h[time + 1..h.len() - 1].to_vec();
    let mut rows = Vec::new();
    for (i, rec) in body.iter().enumerate() {
        if rec.len() == 1 && rec[0].is_empty() {
            continue;
        }
        if rec.len() != header.len() {
            return Err(ui_text::tr!(
                "study_merge.row_has_fields_where_the_header",
                i = i + 2,
                rec = rec.len(),
                header = header.len()
            ));
        }
        let r = &rec[offset..];
        let pick = |names: &[String], start: usize| {
            names
                .iter()
                .enumerate()
                .filter(|(j, _)| !r[start + j].is_empty())
                .map(|(j, n)| (n.clone(), r[start + j].clone()))
                .collect::<BTreeMap<_, _>>()
        };
        rows.push(Row {
            study: if offset == 1 {
                rec[0].clone()
            } else {
                String::new()
            },
            case: r[0].clone(),
            settings: r[1].clone(),
            parameters: pick(&parameters, 2),
            time: r[time].clone(),
            coefficients: pick(&coefficients, time + 1),
            status: r[r.len() - 1].clone(),
        });
    }
    Ok(Table {
        parameters,
        coefficients,
        rows,
    })
}

/// A parameter value as a comparable key: the number's bits (with -0 as 0) or the text.
fn value_key(text: &str) -> String {
    match text.trim().parse::<f64>() {
        Ok(0.0) => "n0".into(),
        Ok(v) => format!("n{:x}", v.to_bits()),
        Err(_) => format!("t{}", text.trim()),
    }
}

/// Merges `first` (named `first_name`) and `second` (named `second_name`, the newer study).
/// A row that already names its study keeps that name.
pub fn merge(first: &Table, first_name: &str, second: &Table, second_name: &str) -> Merged {
    let mut parameters = first.parameters.clone();
    for p in &second.parameters {
        if !parameters.contains(p) {
            parameters.push(p.clone());
        }
    }
    let mut coefficients = first.coefficients.clone();
    for c in &second.coefficients {
        if !coefficients.contains(c) {
            coefficients.push(c.clone());
        }
    }
    let named = |t: &Table, name: &str| {
        t.rows
            .iter()
            .map(|r| {
                let mut r = r.clone();
                if r.study.is_empty() {
                    r.study = name.to_string();
                }
                r
            })
            .collect::<Vec<_>>()
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut index: BTreeMap<Vec<Option<String>>, usize> = BTreeMap::new();
    let mut duplicates = 0;
    for row in named(first, first_name)
        .into_iter()
        .chain(named(second, second_name))
    {
        let key: Vec<Option<String>> = parameters
            .iter()
            .map(|p| row.parameters.get(p).map(|v| value_key(v)))
            .collect();
        match index.get(&key) {
            Some(&at) => {
                duplicates += 1;
                if row.has_results() || !rows[at].has_results() {
                    rows[at] = row;
                }
            }
            None => {
                index.insert(key, rows.len());
                rows.push(row);
            }
        }
    }
    Merged {
        table: Table {
            parameters,
            coefficients,
            rows,
        },
        duplicates,
    }
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// The merged table as CSV: `study,case,settings,<parameters>,time,<coefficients>,status`.
pub fn table_csv(table: &Table) -> String {
    let mut header = vec!["study".to_string(), "case".into(), "settings".into()];
    header.extend(table.parameters.iter().cloned());
    header.push("time".into());
    // MIL-12: every coefficient has an uncertainty column; one from an older table that has none
    // is added, and a coefficient with a value but no uncertainty reads `unquantified`.
    let suffix = crate::study_results::UNCERTAINTY_SUFFIX;
    let mut columns = table.coefficients.clone();
    let plain: Vec<String> = columns
        .iter()
        .filter(|c| !c.ends_with(suffix) && !c.ends_with(crate::study_results::COMPARISON_SUFFIX))
        .cloned()
        .collect();
    for c in plain {
        let name = format!("{c}{suffix}");
        if !columns.contains(&name) {
            columns.push(name);
        }
    }
    header.extend(columns.iter().cloned());
    header.push("status".into());
    let mut lines = vec![header];
    for r in &table.rows {
        let mut line = vec![r.study.clone(), r.case.clone(), r.settings.clone()];
        line.extend(
            table
                .parameters
                .iter()
                .map(|p| r.parameters.get(p).cloned().unwrap_or_default()),
        );
        line.push(r.time.clone());
        line.extend(columns.iter().map(|c| {
            let value = r.coefficients.get(c).cloned().unwrap_or_default();
            match c.strip_suffix(suffix) {
                Some(base) if value.is_empty() && r.coefficients.contains_key(base) => {
                    crate::study_results::UNQUANTIFIED.to_string()
                }
                _ => value,
            }
        }));
        line.push(r.status.clone());
        lines.push(line);
    }
    let mut out = String::new();
    for line in lines {
        out.push_str(
            &line
                .iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

/// A study's name for the `study` column: the file's name without `.csv`.
pub fn study_name(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned()) // path-ok: the file stem only
        .unwrap_or_default()
}

/// The one-line outcome of a merge written to `file_name`.
pub fn outcome_text(merged: &Merged, file_name: &str) -> String {
    let rows = merged.table.rows.len();
    let dups = merged.duplicates;
    ui_text::tr!(
        "study_merge.merged_into_duplicate_left_out",
        rows = rows,
        else_value = if rows == 1 { "row" } else { "rows" },
        file_name = file_name,
        dups = dups,
        tr = if dups == 1 {
            ui_text::tr!("study_merge.row_was")
        } else {
            ui_text::tr!("study_merge.rows_were")
        }
    )
}

/// Reads and merges two results files. The error names the file and the next action.
pub fn merge_files(first: &std::path::Path, second: &std::path::Path) -> Result<Merged, String> {
    let read = |p: &std::path::Path| {
        let file = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = std::fs::read_to_string(p).map_err(|e| {
            ui_text::tr!(
                "study_merge.could_not_read_check_the_file",
                file = file,
                e = e
            )
        })?;
        parse_table(&text).map_err(|e| {
            ui_text::tr!(
                "study_merge.could_not_merge_choose_a_table",
                file = file,
                e = e
            )
        })
    };
    let a = read(first)?;
    let b = read(second)?;
    Ok(merge(&a, &study_name(first), &b, &study_name(second)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "case,settings,alpha,time,Cd,Cl,status\n\
        case-001,alpha = 0,0,500,0.0201,0.01,ok\n\
        case-002,alpha = 4,4,500,0.0222,0.45,ok\n\
        case-003,alpha = 8,8,,,,\"Not run yet. Run it from Run & Monitoring.\"\n";
    const B: &str = "case,settings,alpha,flap,time,Cd,Cl,Cm,status\n\
        case-001,\"alpha = 4, flap = 0\",4.0,0,600,0.0223,0.451,-0.05,ok\n\
        case-002,\"alpha = 8, flap = 0\",8,0,600,0.0301,0.88,-0.07,ok\n\
        case-003,\"alpha = 8, flap = 10\",8,10,600,0.0350,1.02,-0.11,ok\n";

    #[test]
    fn parses_an_exported_table() {
        let t = parse_table(A).unwrap();
        assert_eq!(t.parameters, ["alpha"]);
        assert_eq!(t.coefficients, ["Cd", "Cl"]);
        assert_eq!(t.rows.len(), 3);
        assert_eq!(
            t.rows[2].status,
            "Not run yet. Run it from Run & Monitoring."
        );
        assert!(t.rows[2].coefficients.is_empty());
    }

    #[test]
    fn reads_the_table_results_csv_writes() {
        use crate::study_results::{CaseResult, Coefficients, StudyResults};
        let results = StudyResults {
            cases: vec![CaseResult {
                folder: "case-001".into(),
                label: "alpha = 2, beta = 0".into(),
                parameters: [("alpha".to_string(), 2.0), ("beta".to_string(), 0.0)].into(),
                outcome: Ok(Coefficients {
                    file_name: "coefficient.dat".into(),
                    time: "100".into(),
                    values: vec![("Cd".into(), "1.5e-02".into(), 0.015)],
                }),
                case_setup: None,
            }],
            parameter_names: vec!["alpha".into(), "beta".into()],
            coefficient_names: vec!["Cd".into()],
            current_case_setup: None,
            ..Default::default()
        };
        let t = parse_table(&crate::study_results::results_csv(&results)).unwrap();
        assert_eq!(t.rows[0].settings, "alpha = 2, beta = 0");
        assert_eq!(t.rows[0].coefficients["Cd"], "1.5e-02");
        assert_eq!(t.rows[0].parameters["beta"], "0");
    }

    /// INT-13 pass criterion: two studies merge into one table with no duplicate rows.
    #[test]
    fn two_studies_merge_with_no_duplicate_rows() {
        let m = merge(
            &parse_table(A).unwrap(),
            "wing-a",
            &parse_table(B).unwrap(),
            "wing-b",
        );
        let t = &m.table;
        assert_eq!(t.parameters, ["alpha", "flap"]);
        assert_eq!(t.coefficients, ["Cd", "Cl", "Cm"]);
        // A's alpha 4 has no flap, B's has flap 0: different settings, both kept.
        // A's alpha 8 (not run, no flap) and B's alpha 8 flap 0 differ too.
        assert_eq!(t.rows.len(), 6);
        assert_eq!(m.duplicates, 0);
        let keys: std::collections::BTreeSet<_> = t
            .rows
            .iter()
            .map(|r| format!("{:?}", r.parameters))
            .collect();
        assert_eq!(keys.len(), t.rows.len(), "no two rows share settings");
        let csv = table_csv(t);
        // MIL-12: each coefficient gets an uncertainty column, `unquantified` where it has a value.
        assert!(csv.starts_with(
            "study,case,settings,alpha,flap,time,Cd,Cl,Cm,Cd uncertainty,Cl uncertainty,\
             Cm uncertainty,status\n"
        ));
        assert!(csv.contains(
            "\nwing-a,case-001,alpha = 0,0,,500,0.0201,0.01,,unquantified,unquantified,,ok\n"
        ));
        assert!(csv.contains("\nwing-b,case-001,\"alpha = 4, flap = 0\",4.0,0,600,"));
    }

    #[test]
    fn the_same_study_twice_folds_to_one_copy() {
        let a = parse_table(A).unwrap();
        let m = merge(&a, "old", &a, "new");
        assert_eq!(m.table.rows.len(), 3);
        assert_eq!(m.duplicates, 3);
        assert!(m.table.rows.iter().all(|r| r.study == "new"));
    }

    #[test]
    fn a_row_with_results_wins_over_one_without() {
        let newer = "case,settings,alpha,time,Cd,status\n\
                     case-009,alpha = 8,8.0,700,0.031,ok\n\
                     case-010,alpha = 4,4,,,Solver failed. Open its log.\n";
        let m = merge(
            &parse_table(A).unwrap(),
            "a",
            &parse_table(newer).unwrap(),
            "b",
        );
        assert_eq!(m.duplicates, 2);
        assert_eq!(m.table.rows.len(), 3);
        let alpha = |v: &str| {
            m.table
                .rows
                .iter()
                .find(|r| r.parameters.get("alpha").map(String::as_str) == Some(v))
                .unwrap()
                .clone()
        };
        // The newer, finished alpha 8 replaces the old not-run row (in its place).
        assert_eq!(alpha("8.0").study, "b");
        assert_eq!(m.table.rows[2].case, "case-009");
        // The old finished alpha 4 is kept over the newer failed one.
        assert_eq!(alpha("4").study, "a");
    }

    #[test]
    fn a_merged_table_merges_again_and_keeps_study_names() {
        let ab = merge(&parse_table(A).unwrap(), "a", &parse_table(B).unwrap(), "b");
        let again = parse_table(&table_csv(&ab.table)).unwrap();
        // The written table adds the MIL-12 uncertainty columns; writing it again changes nothing.
        assert_eq!(table_csv(&again), table_csv(&ab.table));
        assert_eq!(again.rows.len(), ab.table.rows.len());
        let m = merge(&again, "ab", &parse_table(B).unwrap(), "b2");
        assert_eq!(m.table.rows.len(), 6);
        assert_eq!(m.duplicates, 3);
        assert!(m.table.rows.iter().any(|r| r.study == "a"));
    }

    #[test]
    fn refuses_a_table_that_is_not_a_results_table() {
        assert!(parse_table("").unwrap_err().contains("empty"));
        assert!(parse_table("x,y\n1,2\n")
            .unwrap_err()
            .contains("not an ORION"));
        let short = "case,settings,alpha,time,Cd,status\ncase-001,a,1,2\n";
        assert!(parse_table(short)
            .unwrap_err()
            .contains("row 2 has 4 fields"));
        assert!(parse_records("\"open").is_err());
    }

    #[test]
    fn reads_crlf_and_a_byte_order_mark() {
        let text = "\u{feff}case,settings,alpha,time,Cd,status\r\ncase-001,a,1,2,0.5,ok\r\n";
        let t = parse_table(text).unwrap();
        assert_eq!(t.rows[0].status, "ok");
    }

    #[test]
    fn merge_files_names_the_file_and_the_action() {
        let dir = crate::study_results::TestDir::new();
        let a = dir.path().join("wing-a.csv");
        let b = dir.path().join("notes.csv");
        std::fs::write(&a, A).unwrap();
        std::fs::write(&b, "hello\n").unwrap();
        let e = merge_files(&a, &b).unwrap_err();
        assert!(
            e.contains("notes.csv") && e.contains("Export results (CSV)"),
            "{e}"
        );
        std::fs::write(&b, B).unwrap();
        let m = merge_files(&a, &b).unwrap();
        assert_eq!(m.table.rows[0].study, "wing-a");
        assert_eq!(m.table.rows[5].study, "notes");
    }
}
