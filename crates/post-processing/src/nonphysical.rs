//! NUM-17: the check for non-physical results. It finds cells whose temperature or density is
//! negative (or zero), whose Mach number is above a limit, and whose turbulence quantities
//! (`k`, `epsilon`, `omega`) are negative. Each finding names the field, how many cells, the
//! worst value, and lists the cells so the screen can show them in the viewport.
//!
//! The Mach number is the case's own `Ma` field when the solver wrote one; otherwise it is
//! worked out per cell from `U` and `T` as `|U| / sqrt(gamma R T)` for air (gamma = 1.4,
//! R = 287.05 J/(kg K)). A case with neither (an incompressible case) has no Mach check, and
//! the result says so rather than passing it silently.

use crate::field_reader::ResultFields;

/// The Mach limit used until the user sets another.
pub const DEFAULT_MACH_LIMIT: f64 = 5.0;
/// Ratio of specific heats used for the Mach number worked out from `T` (air).
pub const GAMMA_AIR: f64 = 1.4;
/// Specific gas constant of air, J/(kg K).
pub const R_AIR: f64 = 287.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `T` at or below 0 K.
    NegativeTemperature,
    /// `rho` at or below 0.
    NegativeDensity,
    /// Mach number above the limit.
    MachAboveLimit,
    /// `k`, `epsilon` or `omega` below 0.
    NegativeTurbulence,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::NegativeTemperature => {
                ui_text::tr!("post_processing.nonphysical.negative_temperature")
            }
            Kind::NegativeDensity => ui_text::tr!("post_processing.nonphysical.negative_density"),
            Kind::MachAboveLimit => {
                ui_text::tr!("post_processing.nonphysical.mach_number_above_the_limit")
            }
            Kind::NegativeTurbulence => {
                ui_text::tr!("post_processing.nonphysical.negative_turbulence_quantity")
            }
        }
    }
}

/// One kind of non-physical value found in one field.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    /// The field it was found in (`T`, `rho`, `Ma`, `k`, …). For a Mach number worked out from
    /// `U` and `T` this is `"Ma (from U and T)"`.
    pub field: String,
    /// The cells, in index order.
    pub cells: Vec<usize>,
    /// The worst value: the lowest for a negative quantity, the highest Mach number.
    pub worst: f64,
}

impl Finding {
    /// One plain sentence: "Negative temperature in T: 12 cells, lowest -3.2."
    pub fn sentence(&self) -> String {
        let n = self.cells.len();
        let cells = if n == 1 {
            ui_text::tr!("post_processing.nonphysical.n_1_cell").to_string()
        } else {
            ui_text::tr!("post_processing.nonphysical.cells", n = n)
        };
        let extreme = match self.kind {
            Kind::MachAboveLimit => "highest",
            _ => "lowest",
        };
        ui_text::tr!(
            "post_processing.nonphysical.in",
            label = self.kind.label(),
            field = self.field,
            cells = cells,
            extreme = extreme,
            worst = format_value(self.worst)
        )
    }
}

fn format_value(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e5 || v.abs() < 1e-3) {
        format!("{v:.3e}")
    } else {
        format!("{}", (v * 1000.0).round() / 1000.0)
    }
}

/// What the check looked at and what it found.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// The fields that were checked, in order (`T`, `rho`, `Ma`, …).
    pub checked: Vec<String>,
    /// The Mach limit used.
    pub mach_limit: f64,
    /// Why the Mach number was not checked, when it was not.
    pub mach_unchecked: Option<String>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    /// Every flagged cell, once, in index order.
    pub fn all_cells(&self) -> Vec<usize> {
        let mut cells: Vec<usize> = self
            .findings
            .iter()
            .flat_map(|f| f.cells.iter().copied())
            .collect();
        cells.sort_unstable();
        cells.dedup();
        cells
    }

    /// The report as plain lines: a heading with the verdict, one line per finding, then what
    /// was checked (and what was not).
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![if self.is_clean() {
            ui_text::tr!("post_processing.nonphysical.non_physical_value_check_none_found")
                .to_string()
        } else {
            ui_text::tr!(
                "post_processing.nonphysical.non_physical_value_check_found",
                findings = if self.findings.len() == 1 {
                    ui_text::tr!("post_processing.nonphysical.n_1_problem").to_string()
                } else {
                    ui_text::tr!(
                        "post_processing.nonphysical.problems",
                        findings = self.findings.len()
                    )
                }
            )
        }];
        lines.extend(self.findings.iter().map(Finding::sentence));
        if self.checked.is_empty() {
            lines.push(
                ui_text::tr!("post_processing.nonphysical.checked_no_temperature_density_mach_or")
                    .to_string(),
            );
        } else {
            lines.push(ui_text::tr!(
                "post_processing.nonphysical.checked_mach_limit",
                checked = self.checked.join(", "),
                mach_limit = format_value(self.mach_limit)
            ));
        }
        if let Some(why) = &self.mach_unchecked {
            lines.push(ui_text::tr!(
                "post_processing.nonphysical.mach_number_not_checked",
                why = why
            ));
        }
        lines
    }
}

/// The cells of `values` that `bad` flags, and the worst value by `worse`.
fn scan(
    values: &[f64],
    bad: impl Fn(f64) -> bool,
    worse: impl Fn(f64, f64) -> bool,
) -> Option<(Vec<usize>, f64)> {
    let mut cells = Vec::new();
    let mut worst: Option<f64> = None;
    for (i, &v) in values.iter().enumerate() {
        if bad(v) {
            cells.push(i);
            worst = Some(match worst {
                Some(w) if !worse(v, w) => w,
                _ => v,
            });
        }
    }
    worst.map(|w| (cells, w))
}

/// NUM-17: checks `fields` (of a mesh with `cell_count` cells) for non-physical values. A NaN
/// counts as non-physical in every field it appears in.
pub fn check(fields: &ResultFields, cell_count: usize, mach_limit: f64) -> Report {
    let mut findings = Vec::new();
    let mut checked = Vec::new();
    let non_positive = |v: f64| v.is_nan() || v <= 0.0;
    let negative = |v: f64| v.is_nan() || v < 0.0;
    let lower = |a: f64, b: f64| a < b || a.is_nan();

    let temperature = fields.scalar_values("T", cell_count);
    if let Some(t) = &temperature {
        checked.push("T".to_string());
        if let Some((cells, worst)) = scan(t, non_positive, lower) {
            findings.push(Finding {
                kind: Kind::NegativeTemperature,
                field: "T".to_string(),
                cells,
                worst,
            });
        }
    }
    if let Some(rho) = fields.scalar_values("rho", cell_count) {
        checked.push("rho".to_string());
        if let Some((cells, worst)) = scan(&rho, non_positive, lower) {
            findings.push(Finding {
                kind: Kind::NegativeDensity,
                field: "rho".to_string(),
                cells,
                worst,
            });
        }
    }

    let mut mach_unchecked = None;
    // not-ui-text: field name
    let mach: Option<(String, Vec<f64>)> = if let Some(ma) = fields.scalar_values("Ma", cell_count)
    {
        // not-ui-text: field name
        Some(("Ma".to_string(), ma))
    } else {
        match (&temperature, fields.vector_values("U", cell_count)) {
            (Some(t), Some(u)) => Some((
                ui_text::tr!("post_processing.nonphysical.ma_from_u_and_t").to_string(),
                t.iter()
                    .zip(&u)
                    .map(|(&t, u)| {
                        let speed = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
                        // A cell with T <= 0 is already flagged; its Mach number is undefined.
                        if t > 0.0 {
                            speed / (GAMMA_AIR * R_AIR * t).sqrt()
                        } else {
                            0.0
                        }
                    })
                    .collect(),
            )),
            _ => {
                mach_unchecked = Some(
                    ui_text::tr!("post_processing.nonphysical.the_results_have_no_ma_field")
                        .to_string(),
                );
                None
            }
        }
    };
    if let Some((name, values)) = mach {
        checked.push(name.clone());
        let above = |v: f64| v.is_nan() || v > mach_limit;
        let higher = |a: f64, b: f64| a > b || a.is_nan();
        if let Some((cells, worst)) = scan(&values, above, higher) {
            findings.push(Finding {
                kind: Kind::MachAboveLimit,
                field: name,
                cells,
                worst,
            });
        }
    }

    for name in ["k", "epsilon", "omega"] {
        if let Some(values) = fields.scalar_values(name, cell_count) {
            checked.push(name.to_string());
            if let Some((cells, worst)) = scan(&values, negative, lower) {
                findings.push(Finding {
                    kind: Kind::NegativeTurbulence,
                    field: name.to_string(),
                    cells,
                    worst,
                });
            }
        }
    }

    Report {
        findings,
        checked,
        mach_limit,
        mach_unchecked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_reader::{FieldData, FieldValue};

    fn scalars(values: &[f64]) -> FieldData {
        FieldData::Scalars(values.to_vec())
    }

    fn vectors(values: &[[f64; 3]]) -> FieldData {
        FieldData::Vectors(values.to_vec())
    }

    fn fields(entries: Vec<(&str, FieldData)>) -> ResultFields {
        let mut f = ResultFields::default();
        for (name, data) in entries {
            f.fields.insert(name.to_string(), data);
        }
        f
    }

    /// NUM-17 acceptance: a field with an injected negative value is found, and the finding
    /// lists exactly that cell.
    #[test]
    fn test_num_17_injected_negative_temperature_is_found_with_its_cell() {
        let mut t = vec![300.0; 100];
        t[42] = -5.0;
        let f = fields(vec![
            ("T", scalars(&t)),
            ("U", vectors(&vec![[10.0, 0.0, 0.0]; 100])),
        ]);
        let report = check(&f, 100, DEFAULT_MACH_LIMIT);
        assert_eq!(report.findings.len(), 1, "{report:?}");
        let finding = &report.findings[0];
        assert_eq!(finding.kind, Kind::NegativeTemperature);
        assert_eq!(finding.cells, vec![42]);
        assert_eq!(finding.worst, -5.0);
        assert_eq!(report.all_cells(), vec![42]);
        assert_eq!(
            finding.sentence(),
            "Negative temperature in T: 1 cell, lowest -5."
        );
        assert_eq!(
            report.lines()[0],
            "Non-physical value check: 1 problem found."
        );
    }

    #[test]
    fn test_num_17_injected_negative_density_is_found() {
        let mut rho = vec![1.2; 10];
        rho[3] = -0.1;
        rho[7] = -0.4;
        let report = check(&fields(vec![("rho", scalars(&rho))]), 10, 5.0);
        assert_eq!(report.findings[0].kind, Kind::NegativeDensity);
        assert_eq!(report.findings[0].cells, vec![3, 7]);
        assert_eq!(report.findings[0].worst, -0.4);
    }

    #[test]
    fn test_num_17_mach_from_u_and_t_above_the_limit_is_found() {
        // a = sqrt(1.4 * 287.05 * 300) ~ 347.2 m/s; 2000 m/s ~ Mach 5.76.
        let t = vec![300.0; 4];
        let u = vec![
            [100.0, 0.0, 0.0],
            [2000.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [300.0, 0.0, 0.0],
        ];
        let report = check(
            &fields(vec![("T", scalars(&t)), ("U", vectors(&u))]),
            4,
            5.0,
        );
        assert_eq!(report.findings.len(), 1);
        let finding = &report.findings[0];
        assert_eq!(finding.kind, Kind::MachAboveLimit);
        assert_eq!(finding.field, "Ma (from U and T)");
        assert_eq!(finding.cells, vec![1]);
        assert!((finding.worst - 5.760).abs() < 0.01, "{}", finding.worst);
        // A higher limit passes the same results.
        assert!(check(
            &fields(vec![("T", scalars(&t)), ("U", vectors(&u))]),
            4,
            6.0
        )
        .is_clean());
    }

    #[test]
    fn test_num_17_a_written_ma_field_is_used_as_is() {
        let report = check(&fields(vec![("Ma", scalars(&[0.5, 7.0, 0.8]))]), 3, 5.0);
        assert_eq!(report.findings[0].field, "Ma");
        assert_eq!(report.findings[0].cells, vec![1]);
        assert!(report.mach_unchecked.is_none());
    }

    #[test]
    fn test_num_17_incompressible_results_say_mach_was_not_checked() {
        let f = fields(vec![
            ("p", scalars(&[0.0, 1.0])),
            ("U", vectors(&[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]])),
            ("k", scalars(&[0.1, 0.2])),
        ]);
        let report = check(&f, 2, 5.0);
        assert!(report.is_clean());
        assert_eq!(report.checked, vec!["k".to_string()]);
        let lines = report.lines();
        assert_eq!(lines[0], "Non-physical value check: none found.");
        assert!(lines
            .iter()
            .any(|l| l.starts_with("Mach number not checked:")));
    }

    #[test]
    fn test_num_17_negative_k_and_nan_are_found() {
        let report = check(
            &fields(vec![("k", scalars(&[0.1, -1e-6, f64::NAN]))]),
            3,
            5.0,
        );
        assert_eq!(report.findings[0].kind, Kind::NegativeTurbulence);
        assert_eq!(report.findings[0].cells, vec![1, 2]);
    }

    #[test]
    fn test_num_17_uniform_fields_are_checked_per_cell() {
        let f = fields(vec![("T", FieldData::Uniform(FieldValue::Scalar(-1.0)))]);
        let report = check(&f, 3, 5.0);
        assert_eq!(report.findings[0].cells, vec![0, 1, 2]);
    }
}
