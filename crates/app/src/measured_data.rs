//! NUM-12: measured data (wind tunnel, flight test, or any other measurement) read from a CSV
//! file and compared with a study's CFD results: the plot shows both, and a table gives the
//! difference at every measured point.
//!
//! The file is a table of numbers with one header line naming its columns (`alpha,CL`). Fields
//! may be separated by commas, semicolons, tabs or spaces; lines starting with `#` are comments.
//! The plotted parameter and coefficient are found by column name (case does not matter, so
//! `CL` matches `Cl`); a file of exactly two columns is read as x then y whatever their names.
//!
//! The CFD value at a measured point is the study's series value at that x, linearly
//! interpolated between the two nearest cases (exact at a case's own x). A measured point
//! outside a series' x range has no CFD value: it is never extrapolated.

use crate::study_results::Series;

/// MIL-04: the pedigree of a data set: where it came from and under what conditions. The file
/// gives it in comment lines (`# source: NASA Langley 14x22 ft tunnel`), one per item; the
/// names may be `source`, `citation`, `date`, `uncertainty` (or `measurement uncertainty`),
/// `conditions` (or `test conditions`) and `distribution` (or `distribution statement`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pedigree {
    pub source: Option<String>,
    pub citation: Option<String>,
    pub date: Option<String>,
    pub uncertainty: Option<String>,
    pub conditions: Option<String>,
    pub distribution: Option<String>,
}

impl Pedigree {
    /// The pedigree in the `#` comment lines of `text`; an item with an empty value is missing.
    pub fn from_comments(text: &str) -> Self {
        let mut p = Pedigree::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some(rest) = line.trim().strip_prefix('#') else {
                continue;
            };
            let Some((key, value)) = rest.split_once(':') else {
                continue;
            };
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            let slot = match key.trim().to_ascii_lowercase().as_str() {
                "source" => &mut p.source,
                "citation" => &mut p.citation,
                "date" => &mut p.date,
                "uncertainty" | "measurement uncertainty" => &mut p.uncertainty,
                "conditions" | "test conditions" => &mut p.conditions,
                "distribution" | "distribution statement" => &mut p.distribution,
                _ => continue,
            };
            *slot = Some(value.to_string());
        }
        p
    }

    fn items(&self) -> [(&'static str, &Option<String>); 6] {
        [
            ("source", &self.source),
            ("citation", &self.citation),
            ("date", &self.date),
            // not-ui-text: measured data file keys
            ("measurement uncertainty", &self.uncertainty),
            // not-ui-text: measured data file keys
            ("test conditions", &self.conditions),
            // not-ui-text: measured data file keys
            ("distribution statement", &self.distribution),
        ]
    }

    /// The names of the items the file does not give.
    pub fn missing(&self) -> Vec<&'static str> {
        self.items()
            .iter()
            .filter(|(_, v)| v.is_none())
            .map(|(n, _)| *n)
            .collect()
    }

    /// The mark every plot and report that uses the data set carries; `None` for a full pedigree.
    pub fn mark(&self) -> Option<String> {
        let missing = self.missing();
        (!missing.is_empty()).then(|| {
            ui_text::tr!(
                "measured_data.missing_pedigree",
                missing = missing.join(", ")
            )
        })
    }

    /// The pedigree as `# ` comment lines for an export: the items given, then the mark.
    pub fn comment_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .items()
            .iter()
            .filter_map(|(n, v)| v.as_ref().map(|v| format!("# {n}: {v}")))
            .collect();
        if let Some(mark) = self.mark() {
            lines.push(format!("# {mark}"));
        }
        lines
    }
}

/// A measured-data file, read.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasuredTable {
    /// MIL-04: the data set's pedigree, read from the file's comment lines.
    pub pedigree: Pedigree,
    /// The file's name (no folder), for notes and the plot legend.
    pub file_name: String,
    /// The header's column names (`column 1`, … when the file has no header).
    pub columns: Vec<String>,
    /// Every data row, one number per column.
    pub rows: Vec<Vec<f64>>,
}

impl MeasuredTable {
    /// MIL-04: the lines every report that uses this data set carries: the file's name, each
    /// pedigree item given, then the missing-pedigree mark when any item is missing (none for
    /// a full pedigree).
    pub fn pedigree_report_lines(&self) -> Vec<String> {
        let mut lines = vec![ui_text::tr!(
            "measured_data.measured_data_set",
            value = self.file_name
        )];
        lines.extend(
            self.pedigree
                .comment_lines()
                .into_iter()
                .map(|l| format!("  {}", l.trim_start_matches("# "))),
        );
        lines
    }
}

/// Splits one line into fields on the file's separator.
fn fields(line: &str, separator: Option<char>) -> Vec<String> {
    match separator {
        Some(c) => line.split(c).map(|f| f.trim().to_string()).collect(),
        None => line.split_whitespace().map(str::to_string).collect(),
    }
}

/// Reads a measured-data table. The error names what is wrong and how to fix it (the caller
/// adds the file's name).
pub fn parse_measured(text: &str, file_name: &str) -> Result<MeasuredTable, String> {
    let lines: Vec<(usize, &str)> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let Some(&(_, first)) = lines.first() else {
        return Err(ui_text::tr!("measured_data.it_has_no_data_give_one").into());
    };
    let separator = [',', ';', '\t'].into_iter().find(|c| first.contains(*c));
    let head = fields(first, separator);
    let numeric = |f: &[String]| f.iter().all(|v| v.parse::<f64>().is_ok());
    let (columns, body) = if numeric(&head) {
        let names = (1..=head.len())
            .map(|i| ui_text::tr!("measured_data.column", i = i))
            .collect();
        (names, &lines[..])
    } else {
        (head, &lines[1..])
    };
    if columns.len() < 2 {
        return Err(ui_text::tr!("measured_data.it_has_fewer_than_two_columns").into());
    }
    let mut rows = Vec::with_capacity(body.len());
    for &(number, line) in body {
        let f = fields(line, separator);
        if f.len() != columns.len() {
            return Err(ui_text::tr!(
                "measured_data.line_has_values_where_the_header",
                number = number,
                f = f.len(),
                columns = columns.len()
            ));
        }
        let values = f
            .iter()
            .map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()))
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(|| {
                ui_text::tr!("measured_data.line_has_a_value_that_is", number = number)
            })?;
        rows.push(values);
    }
    if rows.is_empty() {
        return Err(ui_text::tr!("measured_data.it_has_a_header_but_no").into());
    }
    Ok(MeasuredTable {
        pedigree: Pedigree::from_comments(text),
        file_name: file_name.to_string(),
        columns,
        rows,
    })
}

impl MeasuredTable {
    fn column(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(name.trim()))
    }

    /// MIL-12 / NUM-12: the comparison error `CFD - measured` of the coefficient `coefficient`
    /// at parameter value `x_value`, when the file has columns named after both `x_param` and
    /// the coefficient and `x_value` lies in the measured range (the measured value is
    /// interpolated, never extrapolated). `None` otherwise.
    pub fn comparison_error(
        &self,
        x_param: &str,
        coefficient: &str,
        x_value: f64,
        cfd: f64,
    ) -> Option<f64> {
        let (xi, yi) = (self.column(x_param)?, self.column(coefficient)?);
        let mut points: Vec<[f64; 2]> = self.rows.iter().map(|r| [r[xi], r[yi]]).collect();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        interpolate(&points, x_value).map(|m| cfd - m)
    }

    /// The measured `(x, y)` points for the plotted parameter `x` and coefficient `y`, in the
    /// file's order. The error says which column is missing and how to fix it.
    pub fn points(&self, x: &str, y: &str) -> Result<Vec<[f64; 2]>, String> {
        let (xi, yi) = match (self.column(x), self.column(y)) {
            (Some(xi), Some(yi)) => (xi, yi),
            _ if self.columns.len() == 2 => (0, 1),
            (xi, _) => {
                let missing = if xi.is_none() { x } else { y };
                return Err(ui_text::tr!(
                    "measured_data.has_no_column_named_its_columns",
                    value = self.file_name,
                    missing = missing,
                    columns = self.columns.join(", "),
                    x = x,
                    y = y
                ));
            }
        };
        Ok(self.rows.iter().map(|r| [r[xi], r[yi]]).collect())
    }
}

/// The value of the polyline `points` (sorted by x) at `x`, linearly interpolated; `None`
/// outside its x range.
pub fn interpolate(points: &[[f64; 2]], x: f64) -> Option<f64> {
    let first = points.first()?;
    let last = points.last()?;
    if x < first[0] || x > last[0] {
        return None;
    }
    if let Some(p) = points.iter().find(|p| p[0] == x) {
        return Some(p[1]);
    }
    points.windows(2).find_map(|w| {
        let ([x0, y0], [x1, y1]) = (w[0], w[1]);
        (x0 < x && x < x1).then_some(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
    })
}

/// NUM-12: the measured points on the plot and their difference-table rows.
pub type Comparison = (Vec<[f64; 2]>, Vec<Difference>);

/// One row of the difference table.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// The CFD series compared with (`all cases`, or the other parameters' values).
    pub series: String,
    pub x: f64,
    pub measured: f64,
    /// The CFD value at `x`, `None` outside the series' range.
    pub cfd: Option<f64>,
    /// `cfd - measured`.
    pub difference: Option<f64>,
    /// `(cfd - measured) / |measured| * 100`; `None` when the measured value is zero.
    pub percent: Option<f64>,
}

/// NUM-12: the difference at every measured point from every CFD series, series by series.
pub fn differences(series: &[Series], measured: &[[f64; 2]]) -> Vec<Difference> {
    let mut out = Vec::with_capacity(series.len() * measured.len());
    for s in series {
        for &[x, m] in measured {
            let cfd = interpolate(&s.points, x);
            let difference = cfd.map(|c| c - m);
            let percent = difference.filter(|_| m != 0.0).map(|d| d / m.abs() * 100.0);
            out.push(Difference {
                series: s.name.clone(),
                x,
                measured: m,
                cfd,
                difference,
                percent,
            });
        }
    }
    out
}

/// The difference table as CSV: `series,<x>,measured <y>,CFD <y>,difference,difference %`
/// (empty cells where there is no CFD value).
pub fn differences_csv(rows: &[Difference], x: &str, y: &str) -> String {
    differences_csv_with(rows, x, y, None)
}

/// FAA-03: the ASME V&V 20 verdict of one row: the validation uncertainty and whether the
/// comparison error is within it. `None` when the row has no CFD value.
pub fn validation_of(
    row: &Difference,
    parts: &numerical_trust::asme_vv20::UncertaintyParts,
) -> Option<numerical_trust::asme_vv20::Comparison> {
    row.cfd
        .map(|c| numerical_trust::asme_vv20::compare(c, row.measured, parts))
}

// not-ui-text-block: CSV header
/// The difference table as CSV; with `parts` (FAA-03) two more columns hold the validation
/// uncertainty and `yes` or `no` for whether the comparison error is within it.
pub fn differences_csv_with(
    rows: &[Difference],
    x: &str,
    y: &str,
    parts: Option<&numerical_trust::asme_vv20::UncertaintyParts>,
) -> String {
    let field = |t: &str| {
        if t.contains([',', '"', '\n']) {
            format!("\"{}\"", t.replace('"', "\"\""))
        } else {
            t.to_string()
        }
    };
    let num = |v: Option<f64>| v.map(|v| format!("{v}")).unwrap_or_default();
    let mut out = format!(
        "series,{},{},{},difference,difference %",
        field(x),
        field(&format!("measured {y}")),
        field(&format!("CFD {y}"))
    );
    if parts.is_some() {
        out.push_str(",validation uncertainty,within validation uncertainty");
    }
    out.push('\n');
    for r in rows {
        out.push_str(&format!(
            "{},{},{},{},{},{}",
            field(&r.series),
            r.x,
            r.measured,
            num(r.cfd),
            num(r.difference),
            num(r.percent)
        ));
        if let Some(parts) = parts {
            match validation_of(r, parts) {
                Some(c) => out.push_str(&format!(
                    ",{},{}",
                    c.validation_uncertainty,
                    if c.within { "yes" } else { "no" }
                )),
                None => out.push_str(",,"),
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod pedigree_tests {
    use super::*;

    const FULL: &str = "# source: NASA Langley 14x22 ft tunnel\n# citation: NASA TM-1234\n\
        # date: 1998-05-02\n# measurement uncertainty: 0.002 in CL\n\
        # test conditions: Mach 0.2, Re 2e6, tunnel walls corrected\n\
        # distribution: Distribution A\nalpha,CL\n0,0.1\n2,0.3\n";

    /// MIL-04: a file with full pedigree shows no mark; the same file with the uncertainty
    /// removed shows the missing-pedigree mark naming it.
    #[test]
    fn test_mil_04_full_pedigree_has_no_mark_and_a_missing_item_is_named() {
        let full = parse_measured(FULL, "tunnel.csv").unwrap();
        assert_eq!(full.pedigree.mark(), None);
        assert!(full.pedigree.comment_lines()[0].starts_with("# source: NASA"));
        let without = FULL.replace("# measurement uncertainty: 0.002 in CL\n", "");
        let t = parse_measured(&without, "tunnel.csv").unwrap();
        assert_eq!(
            t.pedigree.mark().as_deref(),
            Some("Missing pedigree: measurement uncertainty")
        );
        assert_eq!(t.rows.len(), 2);
        // No comment lines at all: every item is named.
        let bare = parse_measured("alpha,CL\n0,0.1\n", "b.csv").unwrap();
        assert_eq!(bare.pedigree.missing().len(), 6);
        // A key with an empty value is missing, not present.
        let empty = parse_measured("# source:\nalpha,CL\n0,0.1\n", "e.csv").unwrap();
        assert!(empty.pedigree.source.is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FAA-03: the difference CSV with uncertainty parts holds the validation uncertainty (the
    /// root sum of squares, 0.013 here) and whether each error is within it.
    #[test]
    fn test_faa_03_difference_csv_has_the_validation_verdict() {
        let rows = vec![
            Difference {
                series: "all cases".into(),
                x: 4.0,
                measured: 0.45,
                cfd: Some(0.452),
                difference: Some(0.002),
                percent: Some(0.44),
            },
            Difference {
                series: "all cases".into(),
                x: 8.0,
                measured: 0.88,
                cfd: Some(0.93),
                difference: Some(0.05),
                percent: Some(5.7),
            },
            Difference {
                series: "all cases".into(),
                x: 20.0,
                measured: 1.2,
                cfd: None,
                difference: None,
                percent: None,
            },
        ];
        let parts = numerical_trust::asme_vv20::UncertaintyParts {
            numerical: 0.003,
            input: 0.004,
            measurement: 0.012,
        };
        let csv = differences_csv_with(&rows, "alpha", "CL", Some(&parts));
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[0].ends_with(",validation uncertainty,within validation uncertainty"));
        assert!(lines[1].ends_with(",0.013,yes"), "{}", lines[1]);
        assert!(lines[2].ends_with(",0.013,no"), "{}", lines[2]);
        assert!(lines[3].ends_with(",,,"), "{}", lines[3]);
        assert!(!differences_csv(&rows, "alpha", "CL").contains("validation"));
    }

    fn wind_tunnel_100() -> String {
        // 100 measured points, alpha -4 .. 15.8 deg in 0.2 steps, CL = 0.11 alpha + 0.02.
        let mut text = String::from("# Wind tunnel run 42\nalpha,CL\n");
        for i in 0..100 {
            let a = -4.0 + 0.2 * i as f64;
            text.push_str(&format!("{a},{}\n", 0.11 * a + 0.02));
        }
        text
    }

    /// NUM-12 pass criterion: a CSV of 100 measured points loads, and the difference table
    /// equals a hand calculation.
    #[test]
    fn test_num_12_hundred_points_load_and_differences_match_by_hand() {
        let t = parse_measured(&wind_tunnel_100(), "wt.csv").unwrap();
        assert_eq!(t.rows.len(), 100);
        let measured = t.points("alpha", "Cl").unwrap(); // CL matches Cl
        assert_eq!(measured.len(), 100);
        // CFD: cases at alpha 0, 4, 8, 12 with CL 0.0, 0.48, 0.90, 1.20.
        let cfd = Series {
            name: "all cases".into(),
            points: vec![[0.0, 0.0], [4.0, 0.48], [8.0, 0.90], [12.0, 1.20]],
        };
        let rows = differences(std::slice::from_ref(&cfd), &measured);
        assert_eq!(rows.len(), 100);
        // alpha -4 .. -0.2: outside the CFD range, no CFD value.
        assert!(rows[..20]
            .iter()
            .all(|r| r.cfd.is_none() && r.difference.is_none()));
        // By hand at alpha 5.0 (i = 45): CFD = 0.48 + (0.90 - 0.48) * (5 - 4) / 4 = 0.585;
        // measured = 0.11 * 5 + 0.02 = 0.57; difference 0.015; 0.015 / 0.57 = 2.6316 %.
        let r = &rows[45];
        assert!((r.x - 5.0).abs() < 1e-9);
        assert!((r.cfd.unwrap() - 0.585).abs() < 1e-12);
        assert!((r.measured - 0.57).abs() < 1e-12);
        assert!((r.difference.unwrap() - 0.015).abs() < 1e-12);
        assert!((r.percent.unwrap() - 2.631_578_947).abs() < 1e-6);
        // At a case's own alpha (8.0, i = 60): CFD is that case's value exactly.
        assert!((rows[60].cfd.unwrap() - 0.90).abs() < 1e-12);
        // Every row against an independent hand calculation.
        for r in &rows {
            let Some(c) = r.cfd else { continue };
            let by_hand = if r.x <= 4.0 {
                0.12 * r.x
            } else if r.x <= 8.0 {
                0.48 + 0.105 * (r.x - 4.0)
            } else {
                0.90 + 0.075 * (r.x - 8.0)
            };
            assert!(
                (c - by_hand).abs() < 1e-12,
                "alpha {}: {c} vs {by_hand}",
                r.x
            );
            assert!((r.difference.unwrap() - (by_hand - r.measured)).abs() < 1e-12);
        }
        // Beyond alpha 12: outside again.
        assert!(rows[81..].iter().all(|r| r.cfd.is_none()));
    }

    #[test]
    fn reads_separators_headers_and_comments() {
        let t = parse_measured("# c\nalpha;Cd;Cl\n0;0.01;0.1\n2;0.012;0.3\n", "a.csv").unwrap();
        assert_eq!(t.columns, ["alpha", "Cd", "Cl"]);
        assert_eq!(
            t.points("alpha", "cl").unwrap(),
            vec![[0.0, 0.1], [2.0, 0.3]]
        );
        let t = parse_measured("0\t0.1\n2\t0.3\n", "b.txt").unwrap();
        assert_eq!(t.columns, ["column 1", "column 2"]);
        assert_eq!(
            t.points("alpha", "Cl").unwrap(),
            vec![[0.0, 0.1], [2.0, 0.3]]
        );
        let t = parse_measured("a b\n1 2\n", "c.dat").unwrap();
        assert_eq!(t.rows, vec![vec![1.0, 2.0]]);
    }

    #[test]
    fn errors_name_the_problem_and_the_fix() {
        assert!(parse_measured("", "x").unwrap_err().contains("no data"));
        assert!(parse_measured("alpha\n1\n", "x")
            .unwrap_err()
            .contains("two columns"));
        assert!(parse_measured("a,b\n", "x")
            .unwrap_err()
            .contains("no data lines"));
        let e = parse_measured("a,b\n1,2\n3\n", "x").unwrap_err();
        assert!(e.contains("line 3 has 1 values"), "{e}");
        let e = parse_measured("a,b\n1,two\n", "x").unwrap_err();
        assert!(e.contains("line 2") && e.contains("not a number"), "{e}");
        let t = parse_measured("alpha,beta,CL\n1,0,0.1\n", "wt.csv").unwrap();
        let e = t.points("alpha", "Cd").unwrap_err();
        assert!(e.contains("wt.csv has no column named 'Cd'"), "{e}");
        assert!(e.contains("alpha, beta, CL"), "{e}");
    }

    #[test]
    fn interpolation_never_extrapolates() {
        let p = [[0.0, 0.0], [2.0, 2.0]];
        assert_eq!(interpolate(&p, 1.0), Some(1.0));
        assert_eq!(interpolate(&p, 2.0), Some(2.0));
        assert_eq!(interpolate(&p, 2.1), None);
        assert_eq!(interpolate(&p, -0.1), None);
        assert_eq!(interpolate(&[], 0.0), None);
        assert_eq!(interpolate(&[[1.0, 5.0]], 1.0), Some(5.0));
    }

    #[test]
    fn zero_measured_value_has_no_percent_and_csv_has_empty_cells() {
        let s = Series {
            name: "flap = 0, M = 0.3".into(),
            points: vec![[0.0, 0.1], [4.0, 0.5]],
        };
        let rows = differences(&[s], &[[0.0, 0.0], [10.0, 1.0]]);
        assert_eq!(rows[0].difference, Some(0.1));
        assert_eq!(rows[0].percent, None);
        let csv = differences_csv(&rows, "alpha", "Cl");
        assert_eq!(
            csv,
            "series,alpha,measured Cl,CFD Cl,difference,difference %\n\
             \"flap = 0, M = 0.3\",0,0,0.1,0.1,\n\
             \"flap = 0, M = 0.3\",10,1,,,\n"
        );
    }
}
