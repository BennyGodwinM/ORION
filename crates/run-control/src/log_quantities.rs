//! MON-07: quantities read from the solver log as it streams in, to plot against the iteration:
//! the time step continuity errors (`sum local`, `global`, `cumulative`) that every
//! incompressible solver prints, and the minimum and maximum of a field in the `bounding`
//! lines OpenFOAM prints when it clips a field that must stay positive:
//!
//! ```text
//! time step continuity errors : sum local = 1.19733, global = 0.179883, cumulative = 0.179883
//! bounding epsilon, min: -1.98669 max: 1080.25 average: 47.5305
//! ```
//!
//! A `bounding` line exists only for the iterations where the solver clipped, so a field's
//! minimum and maximum series have points only there. The x value is the log's `Time = ` (the
//! iteration of a steady run).

use std::collections::BTreeMap;

/// The series names.
// not-ui-text: series name stored in plot settings and matched by prefix
pub const CONTINUITY_LOCAL: &str = "Continuity sum local";
// not-ui-text: series name stored in plot settings and matched by prefix
pub const CONTINUITY_GLOBAL: &str = "Continuity global";
// not-ui-text: series name stored in plot settings and matched by prefix
pub const CONTINUITY_CUMULATIVE: &str = "Continuity cumulative";

/// Follows a run's log and collects its quantities by name, each as `[time, value]` points.
#[derive(Clone, Debug, Default)]
pub struct QuantityTracker {
    time: Option<f64>,
    series: BTreeMap<String, Vec<[f64; 2]>>,
    /// Series a `fieldMinMax` file gives (every iteration): the sparser `bounding` lines no
    /// longer add to these.
    from_file: std::collections::BTreeSet<String>,
}

impl QuantityTracker {
    /// Every series so far, by name.
    pub fn series(&self) -> &BTreeMap<String, Vec<[f64; 2]>> {
        &self.series
    }

    /// The names of the continuity series (always present once one line was read).
    pub fn is_continuity(name: &str) -> bool {
        name.starts_with("Continuity ")
    }

    /// MON-07: sets `field`'s minimum and maximum series from `fieldMinMax` rows. With `reset`
    /// the file was rewritten, so the earlier points of those series are dropped.
    pub fn add_field_ranges(&mut self, rows: &[crate::field_min_max::FieldRange], reset: bool) {
        if reset {
            for name in std::mem::take(&mut self.from_file) {
                self.series.remove(&name);
            }
        }
        for row in rows {
            for (prefix, value) in [("min", row.min), ("max", row.max)] {
                let name = format!("{prefix} {}", row.field);
                if !value.is_finite() {
                    continue;
                }
                if self.from_file.insert(name.clone()) {
                    self.series.remove(&name);
                }
                self.series.entry(name).or_default().push([row.time, value]);
            }
        }
    }

    fn push(&mut self, name: String, value: f64) {
        if self.from_file.contains(&name) {
            return;
        }
        if let (Some(t), true) = (self.time, value.is_finite()) {
            self.series.entry(name).or_default().push([t, value]);
        }
    }

    /// Reads newly arrived log lines.
    pub fn feed_lines(&mut self, lines: &[String]) {
        for line in lines {
            let line = line.trim();
            if let Some(time) = line.strip_prefix("Time = ") {
                let t = time.trim().trim_end_matches('s');
                self.time = t.parse().ok();
            } else if let Some(rest) = line.strip_prefix("time step continuity errors :") {
                for (key, name) in [
                    // not-ui-text: matched against the solver log
                    ("sum local = ", CONTINUITY_LOCAL),
                    // not-ui-text: matched against the solver log
                    ("global = ", CONTINUITY_GLOBAL),
                    // not-ui-text: matched against the solver log
                    ("cumulative = ", CONTINUITY_CUMULATIVE),
                ] {
                    if let Some(value) = number_after(rest, key) {
                        self.push(name.to_string(), value);
                    }
                }
            } else if let Some(rest) = line.strip_prefix("bounding ") {
                if let Some((field, values)) = rest.split_once(", min: ") {
                    let field = field.trim();
                    let min: Option<f64> = values
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse().ok());
                    // not-ui-text: matched against the solver log
                    let max = number_after(values, "max: ");
                    if let (Some(min), Some(max)) = (min, max) {
                        if !(min.is_finite() && max.is_finite()) {
                            continue;
                        }
                        // not-ui-text: series name stored in plot settings and matched by prefix
                        self.push(format!("min {field}"), min);
                        // not-ui-text: series name stored in plot settings and matched by prefix
                        self.push(format!("max {field}"), max);
                    }
                }
            }
        }
    }
}

/// The number right after `key` in `text`, up to a comma or space.
fn number_after(text: &str, key: &str) -> Option<f64> {
    let rest = text.split_once(key)?.1;
    rest.split([',', ' ']).next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn continuity_errors_are_read_per_time() {
        let mut t = QuantityTracker::default();
        t.feed_lines(&lines(
            "Time = 1\ntime step continuity errors : sum local = 1.19733, global = 0.179883, cumulative = 0.179883\n\
             Time = 2\ntime step continuity errors : sum local = 4.02676e-3, global = -0.102657, cumulative = 0.28254",
        ));
        assert_eq!(
            t.series()[CONTINUITY_LOCAL],
            [[1.0, 1.19733], [2.0, 4.02676e-3]]
        );
        assert_eq!(
            t.series()[CONTINUITY_GLOBAL],
            [[1.0, 0.179883], [2.0, -0.102657]]
        );
        assert_eq!(t.series()[CONTINUITY_CUMULATIVE][1], [2.0, 0.28254]);
    }

    #[test]
    fn bounding_lines_give_each_fields_minimum_and_maximum() {
        let mut t = QuantityTracker::default();
        t.feed_lines(&lines(
            "Time = 3\nbounding epsilon, min: -1.98669 max: 1080.25 average: 47.5305\n\
             Time = 4\nbounding epsilon, min: -40.6096 max: 23853.2 average: 84.8817\n\
             bounding k, min: -1e-05 max: 2 average: 0.1",
        ));
        assert_eq!(
            t.series()["min epsilon"],
            [[3.0, -1.98669], [4.0, -40.6096]]
        );
        assert_eq!(t.series()["max epsilon"], [[3.0, 1080.25], [4.0, 23853.2]]);
        assert_eq!(t.series()["min k"], [[4.0, -1e-5]]);
    }

    #[test]
    fn nothing_is_recorded_before_a_time_and_other_lines_are_ignored() {
        let mut t = QuantityTracker::default();
        t.feed_lines(&lines(
            "time step continuity errors : sum local = 1, global = 2, cumulative = 3\nTime = 1s\n\
             smoothSolver:  Solving for Ux, Initial residual = 1, Final residual = 0.1, No Iterations 1\n\
             bounding k, min: nan max: 1 average: 1",
        ));
        assert!(t.series().is_empty());
    }

    #[test]
    fn field_min_max_rows_take_over_from_the_bounding_lines() {
        let mut t = QuantityTracker::default();
        t.feed_lines(&lines(
            "Time = 1\nbounding epsilon, min: -1 max: 5 average: 2",
        ));
        let row = |time, min, max| crate::field_min_max::FieldRange {
            time,
            field: "epsilon".into(),
            min,
            max,
        };
        t.add_field_ranges(&[row(1.0, -1.0, 5.0), row(2.0, 0.0, 6.0)], false);
        assert_eq!(t.series()["max epsilon"], vec![[1.0, 5.0], [2.0, 6.0]]);
        t.feed_lines(&lines(
            "Time = 3\nbounding epsilon, min: -9 max: 9 average: 2",
        ));
        assert_eq!(
            t.series()["min epsilon"].len(),
            2,
            "the file is the source now"
        );
        t.add_field_ranges(&[row(1.0, 0.0, 1.0)], true);
        assert_eq!(t.series()["max epsilon"], vec![[1.0, 1.0]]);
    }
}
