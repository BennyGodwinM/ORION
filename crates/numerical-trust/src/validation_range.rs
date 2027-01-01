//! FAA-02: the range of conditions a validation comparison (NUM-12) covers, and the check of a
//! result's conditions against those ranges.
//!
//! A validation range records the Mach number, Reynolds number, angle of attack, sideslip and
//! configuration a measured data set covers. A result whose conditions lie outside every range
//! recorded for the same configuration is *extrapolated*, and the check names the parameter
//! (or parameters) outside. A result of a configuration with no range at all is *not validated*.
//! A parameter a range does not record is not held against it, but the verdict lists it so the
//! gap is visible.

use serde::{Deserialize, Serialize};

/// The conditions a range can cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Condition {
    Mach,
    Reynolds,
    Alpha,
    Beta,
}

impl Condition {
    pub const ALL: [Condition; 4] = [
        Condition::Mach,
        Condition::Reynolds,
        Condition::Alpha,
        Condition::Beta,
    ];

    /// The name a verdict uses.
    pub fn label(self) -> &'static str {
        match self {
            Condition::Mach => ui_text::tr!("numerical_trust.validation_range.mach_number"),
            Condition::Reynolds => ui_text::tr!("numerical_trust.validation_range.reynolds_number"),
            Condition::Alpha => ui_text::tr!("numerical_trust.validation_range.angle_of_attack"),
            Condition::Beta => "sideslip",
        }
    }
}

/// One validation comparison's coverage. A bound that is `None` is not recorded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ValidationRange {
    /// What the range is from (`NACA 0012 tunnel run 3`).
    pub name: String,
    /// The configuration the data was measured on (`clean wing`, `flap 20`).
    pub configuration: String,
    #[serde(default)]
    pub mach: Option<(f64, f64)>,
    #[serde(default)]
    pub reynolds: Option<(f64, f64)>,
    #[serde(default)]
    pub alpha_deg: Option<(f64, f64)>,
    #[serde(default)]
    pub beta_deg: Option<(f64, f64)>,
}

impl ValidationRange {
    pub fn bound(&self, c: Condition) -> Option<(f64, f64)> {
        match c {
            Condition::Mach => self.mach,
            Condition::Reynolds => self.reynolds,
            Condition::Alpha => self.alpha_deg,
            Condition::Beta => self.beta_deg,
        }
    }

    pub fn set_bound(&mut self, c: Condition, bound: Option<(f64, f64)>) {
        match c {
            Condition::Mach => self.mach = bound,
            Condition::Reynolds => self.reynolds = bound,
            Condition::Alpha => self.alpha_deg = bound,
            Condition::Beta => self.beta_deg = bound,
        }
    }

    /// The range as one line: `Mach 0.2 to 0.6, angle of attack -4 to 12 deg`.
    pub fn describe(&self) -> String {
        let parts: Vec<String> = Condition::ALL
            .iter()
            .filter_map(|c| {
                self.bound(*c).map(|(lo, hi)| {
                    ui_text::tr!(
                        "numerical_trust.validation_range.to",
                        label = c.label(),
                        lo = num(lo),
                        hi = num(hi)
                    )
                })
            })
            .collect();
        if parts.is_empty() {
            ui_text::tr!("numerical_trust.validation_range.no_condition_recorded").to_string()
        } else {
            parts.join(", ")
        }
    }
}

fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The conditions of one result. A condition that is `None` is not known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conditions {
    pub configuration: String,
    pub mach: Option<f64>,
    pub reynolds: Option<f64>,
    pub alpha_deg: Option<f64>,
    pub beta_deg: Option<f64>,
}

impl Conditions {
    pub fn value(&self, c: Condition) -> Option<f64> {
        match c {
            Condition::Mach => self.mach,
            Condition::Reynolds => self.reynolds,
            Condition::Alpha => self.alpha_deg,
            Condition::Beta => self.beta_deg,
        }
    }
}

/// What the check says about one result.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// Inside a range of the same configuration. `unchecked` are the conditions the range does
    /// not record or the result does not give.
    Within {
        range: String,
        unchecked: Vec<Condition>,
    },
    /// Outside every range of the same configuration: the parameters outside the nearest range.
    Extrapolated {
        range: String,
        outside: Vec<Condition>,
    },
    /// No range is recorded for the result's configuration.
    NotValidated,
}

impl Verdict {
    /// The mark a table shows: `within`, `extrapolated: Mach number`, `not validated`.
    pub fn mark(&self) -> String {
        match self {
            Verdict::Within { .. } => {
                ui_text::tr!("numerical_trust.validation_range.within_the_validated_range")
                    .to_string()
            }
            Verdict::Extrapolated { outside, .. } => ui_text::tr!(
                "numerical_trust.validation_range.extrapolated_outside",
                value = outside
                    .iter()
                    .map(|c| c.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Verdict::NotValidated => {
                ui_text::tr!("numerical_trust.validation_range.not_validated_no_range_for_this")
                    .to_string()
            }
        }
    }

    pub fn is_extrapolated(&self) -> bool {
        matches!(self, Verdict::Extrapolated { .. })
    }
}

fn same_configuration(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// The parameters of `conditions` outside `range`, and those it cannot check.
fn compare(range: &ValidationRange, conditions: &Conditions) -> (Vec<Condition>, Vec<Condition>) {
    let (mut outside, mut unchecked) = (Vec::new(), Vec::new());
    for c in Condition::ALL {
        match (range.bound(c), conditions.value(c)) {
            (Some((lo, hi)), Some(v)) => {
                let slack = 1e-9 * lo.abs().max(hi.abs()).max(1.0);
                if v < lo - slack || v > hi + slack {
                    outside.push(c);
                }
            }
            _ => unchecked.push(c),
        }
    }
    (outside, unchecked)
}

/// Checks `conditions` against `ranges`: within one range of the same configuration, or
/// extrapolated (naming the parameters outside the range with the fewest), or not validated.
pub fn assess(ranges: &[ValidationRange], conditions: &Conditions) -> Verdict {
    let mut nearest: Option<(&ValidationRange, Vec<Condition>)> = None;
    for range in ranges
        .iter()
        .filter(|r| same_configuration(&r.configuration, &conditions.configuration))
    {
        let (outside, unchecked) = compare(range, conditions);
        if outside.is_empty() {
            return Verdict::Within {
                range: range.name.clone(),
                unchecked,
            };
        }
        if nearest
            .as_ref()
            .is_none_or(|(_, o)| outside.len() < o.len())
        {
            nearest = Some((range, outside));
        }
    }
    match nearest {
        Some((range, outside)) => Verdict::Extrapolated {
            range: range.name.clone(),
            outside,
        },
        None => Verdict::NotValidated,
    }
}

/// The range of the columns of a measured data set: for each condition, the smallest and largest
/// value of the column `names` finds (case does not matter). `columns` are the headers and
/// `rows` the data.
pub fn range_from_columns(
    name: &str,
    configuration: &str,
    columns: &[String],
    rows: &[Vec<f64>],
) -> ValidationRange {
    let mut range = ValidationRange {
        name: name.to_string(),
        configuration: configuration.to_string(),
        ..Default::default()
    };
    let aliases = |c: Condition| -> &'static [&'static str] {
        match c {
            Condition::Mach => &["mach", "m", "ma"],
            Condition::Reynolds => &["re", "reynolds", "rn"],
            Condition::Alpha => &["alpha", "aoa", "a"],
            Condition::Beta => &["beta", "sideslip", "b"],
        }
    };
    for c in Condition::ALL {
        let Some(i) = columns
            .iter()
            .position(|h| aliases(c).contains(&h.trim().to_ascii_lowercase().as_str()))
        else {
            continue;
        };
        let values: Vec<f64> = rows.iter().filter_map(|r| r.get(i).copied()).collect();
        if let (Some(lo), Some(hi)) = (
            values.iter().copied().reduce(f64::min),
            values.iter().copied().reduce(f64::max),
        ) {
            range.set_bound(c, Some((lo, hi)));
        }
    }
    range
}

/// Reads a bound from `text`: `0.2, 0.6` or `0.2 to 0.6`; empty is none. The error names the fix.
pub fn parse_bound(label: &str, text: &str) -> Result<Option<(f64, f64)>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let numbers: Vec<&str> = text
        .split([',', ';'])
        .flat_map(|p| p.split(" to "))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let bad = || {
        ui_text::tr!(
            "numerical_trust.validation_range.the_range_is_not_two_numbers",
            label = label,
            text = text
        )
    };
    let [lo, hi] = numbers[..] else {
        return Err(bad());
    };
    let (lo, hi) = (
        lo.parse::<f64>().ok().filter(|v| v.is_finite()),
        hi.parse::<f64>().ok().filter(|v| v.is_finite()),
    );
    match (lo, hi) {
        (Some(lo), Some(hi)) if lo <= hi => Ok(Some((lo, hi))),
        (Some(_), Some(_)) => Err(ui_text::tr!(
            "numerical_trust.validation_range.the_range_has_its_highest_value",
            label = label,
            text = text
        )),
        _ => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mach_range(lo: f64, hi: f64) -> ValidationRange {
        ValidationRange {
            name: "tunnel".into(),
            configuration: "clean wing".into(),
            mach: Some((lo, hi)),
            ..Default::default()
        }
    }

    fn at(mach: f64) -> Conditions {
        Conditions {
            configuration: "clean wing".into(),
            mach: Some(mach),
            ..Default::default()
        }
    }

    /// FAA-02: with a validation set over Mach 0.2 to 0.6, a run at Mach 0.5 shows no mark and a
    /// run at Mach 0.8 shows the extrapolated mark with Mach as the parameter outside.
    #[test]
    fn test_faa_02_mach_0_5_is_within_and_mach_0_8_is_extrapolated() {
        let ranges = [mach_range(0.2, 0.6)];
        let inside = assess(&ranges, &at(0.5));
        assert!(!inside.is_extrapolated());
        assert!(matches!(inside, Verdict::Within { .. }));
        let outside = assess(&ranges, &at(0.8));
        assert_eq!(
            outside,
            Verdict::Extrapolated {
                range: "tunnel".into(),
                outside: vec![Condition::Mach]
            }
        );
        assert_eq!(outside.mark(), "extrapolated: Mach number outside");
        // The edges are inside.
        assert!(!assess(&ranges, &at(0.2)).is_extrapolated());
        assert!(!assess(&ranges, &at(0.6)).is_extrapolated());
    }

    /// FAA-02: outside every range for the same configuration; one range that covers it is enough;
    /// another configuration's range does not count; no range at all is not validated.
    #[test]
    fn test_faa_02_configurations_and_several_ranges() {
        let mut flap = mach_range(0.5, 0.9);
        flap.configuration = "flap 20".into();
        let ranges = [mach_range(0.2, 0.6), flap.clone()];
        // Mach 0.8 is inside the flap range but the result is the clean wing.
        assert!(assess(&ranges, &at(0.8)).is_extrapolated());
        let mut on_flap = at(0.8);
        on_flap.configuration = "Flap 20 ".into();
        assert!(!assess(&ranges, &on_flap).is_extrapolated());
        // Two ranges of one configuration: the union is not the test, each range is.
        let both = [mach_range(0.2, 0.4), mach_range(0.5, 0.7)];
        assert!(!assess(&both, &at(0.6)).is_extrapolated());
        assert!(assess(&both, &at(0.45)).is_extrapolated());
        let mut other = at(0.3);
        other.configuration = "gear down".into();
        assert_eq!(assess(&ranges, &other), Verdict::NotValidated);
        assert_eq!(assess(&[], &at(0.3)), Verdict::NotValidated);
    }

    /// FAA-02: every parameter outside is named; a parameter the range does not record is
    /// listed as unchecked, not held against the result.
    #[test]
    fn test_faa_02_names_each_parameter_outside_and_lists_the_unchecked() {
        let range = ValidationRange {
            name: "run 3".into(),
            configuration: "clean wing".into(),
            mach: Some((0.2, 0.6)),
            alpha_deg: Some((-4.0, 12.0)),
            ..Default::default()
        };
        let conditions = Conditions {
            configuration: "clean wing".into(),
            mach: Some(0.7),
            alpha_deg: Some(14.0),
            reynolds: Some(3e6),
            ..Default::default()
        };
        assert_eq!(
            assess(std::slice::from_ref(&range), &conditions),
            Verdict::Extrapolated {
                range: "run 3".into(),
                outside: vec![Condition::Mach, Condition::Alpha]
            }
        );
        let ok = Conditions {
            mach: Some(0.5),
            alpha_deg: Some(2.0),
            ..conditions
        };
        let Verdict::Within { unchecked, .. } = assess(&[range], &ok) else {
            panic!("not within")
        };
        assert_eq!(
            unchecked,
            vec![Condition::Reynolds, Condition::Beta],
            "Re is given but not recorded; beta is neither"
        );
    }

    /// FAA-02: the range of a measured data set is its columns' lowest and highest values.
    #[test]
    fn test_faa_02_range_from_measured_columns() {
        let columns: Vec<String> = ["alpha", "CL", "Mach"].map(String::from).to_vec();
        let rows = vec![
            vec![-2.0, -0.2, 0.3],
            vec![4.0, 0.45, 0.3],
            vec![10.0, 1.0, 0.5],
        ];
        let r = range_from_columns("run 1", "clean wing", &columns, &rows);
        assert_eq!(r.alpha_deg, Some((-2.0, 10.0)));
        assert_eq!(r.mach, Some((0.3, 0.5)));
        assert_eq!(r.reynolds, None);
        assert_eq!(
            r.describe(),
            "Mach number 0.3 to 0.5, angle of attack -2 to 10"
        );
    }

    #[test]
    fn test_faa_02_bounds_parse_and_name_the_fix() {
        assert_eq!(parse_bound("Mach", "0.2, 0.6").unwrap(), Some((0.2, 0.6)));
        assert_eq!(parse_bound("Mach", "0.2 to 0.6").unwrap(), Some((0.2, 0.6)));
        assert_eq!(parse_bound("Mach", " ").unwrap(), None);
        assert!(parse_bound("Mach", "0.6, 0.2")
            .unwrap_err()
            .contains("lowest value first"));
        assert!(parse_bound("Mach", "fast")
            .unwrap_err()
            .contains("two numbers"));
    }
}
