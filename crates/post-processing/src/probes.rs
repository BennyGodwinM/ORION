//! PST-10: reads the `probes` function object's output (`postProcessing/<name>/<start time>/<field>`)
//! into one time history per probe.
//!
//! The file starts with one `# Probe N (x y z)` line per probe, then a `# Time` header, then one
//! row per time step: the time, then each probe's value (a number, or `(x y z)` for a vector).
//! A probe outside the mesh is written as a very large number by OpenFOAM; it is kept as read.
//! A run restarted from a later time writes a new start-time folder: the folders are read in
//! time order and a row whose time is not later than the last one kept is skipped.

use std::path::{Path, PathBuf};

/// One probe's location and its value history.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeSeries {
    pub location: [f64; 3],
    /// One value per time; a vector has three components.
    pub values: Vec<Vec<f64>>,
}

/// A probes file: the times and each probe's values at them.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeHistory {
    pub field: String,
    pub times: Vec<f64>,
    pub probes: Vec<ProbeSeries>,
}

impl ProbeHistory {
    /// Probe `probe`'s signal: the scalar, or the vector `component` (0, 1, 2) or its magnitude
    /// (`None`).
    pub fn signal(&self, probe: usize, component: Option<usize>) -> Option<Vec<f64>> {
        let series = self.probes.get(probe)?;
        series
            .values
            .iter()
            .map(|v| match (v.len(), component) {
                (1, _) => Some(v[0]),
                (_, Some(c)) => v.get(c).copied(),
                (_, None) => Some(v.iter().map(|x| x * x).sum::<f64>().sqrt()),
            })
            .collect()
    }
}

fn parse_location(text: &str) -> Option<[f64; 3]> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let v: Vec<f64> = inner
        .split_whitespace()
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

/// Splits a data row into the time and its value groups (a number, or the numbers in `( )`).
pub(crate) fn parse_row(line: &str) -> Option<(f64, Vec<Vec<f64>>)> {
    let spaced = line.replace('(', " ( ").replace(')', " ) ");
    let mut tokens = spaced.split_whitespace();
    let time: f64 = tokens.next()?.parse().ok()?;
    let mut groups = Vec::new();
    let mut open: Option<Vec<f64>> = None;
    for t in tokens {
        match t {
            "(" => open = Some(Vec::new()),
            ")" => groups.push(open.take()?),
            _ => {
                let x: f64 = t.parse().ok()?;
                match open.as_mut() {
                    Some(v) => v.push(x),
                    None => groups.push(vec![x]),
                }
            }
        }
    }
    open.is_none().then_some((time, groups))
}

/// Parses one probes file's text; `field` names the history.
pub fn parse_probes(field: &str, text: &str) -> Result<ProbeHistory, String> {
    parse_probes_with(field, text, None)
}

/// As [`parse_probes`], with the probe locations the case's controlDict lists now (MON-06): a
/// probe removed (or added) while the solver ran changes the row width without the header
/// being rewritten, and the current list says which probes the rows hold after the change.
pub fn parse_probes_with(
    field: &str,
    text: &str,
    current: Option<&[[f64; 3]]>,
) -> Result<ProbeHistory, String> {
    let mut history = ProbeHistory {
        field: field.into(),
        times: Vec::new(),
        probes: Vec::new(),
    };
    append(&mut history, text, current)?;
    if history.times.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.probes.the_probes_file_for_has_no",
            field = field
        ));
    }
    Ok(history)
}

fn same_point(a: &[f64; 3], b: &[f64; 3]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0))
}

/// The series each value group of a row of `current.len()` groups belongs to: a group goes to
/// the series with the same location, and a location no series has gets a new series with no
/// value before the `earlier` times already read.
fn remap_groups(history: &mut ProbeHistory, current: &[[f64; 3]], widths: &[usize]) -> Vec<usize> {
    let earlier = history.times.len();
    let mut taken = vec![false; history.probes.len()];
    current
        .iter()
        .enumerate()
        .map(|(k, point)| {
            let found = history
                .probes
                .iter()
                .enumerate()
                .position(|(s, series)| !taken[s] && same_point(&series.location, point));
            match found {
                Some(s) => {
                    taken[s] = true;
                    s
                }
                None => {
                    history.probes.push(ProbeSeries {
                        location: *point,
                        values: vec![vec![f64::NAN; widths[k]]; earlier],
                    });
                    taken.push(true);
                    history.probes.len() - 1
                }
            }
        })
        .collect()
}

fn append(
    history: &mut ProbeHistory,
    text: &str,
    current: Option<&[[f64; 3]]>,
) -> Result<(), String> {
    let field = history.field.clone();
    // The series each value group of a row belongs to (the identity until a probe is removed).
    let mut active: Vec<usize> = (0..history.probes.len()).collect();
    let mut locations = Vec::new();
    for line in crate::foam_files::complete_lines(text).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim();
            if let Some(rest) = rest.strip_prefix("Probe") {
                // "N (x y z)"
                let open = rest.find('(').unwrap_or(rest.len());
                if let Some(p) = parse_location(&rest[open..]) {
                    locations.push(p);
                }
            }
            continue;
        }
        if history.probes.is_empty() {
            if locations.is_empty() {
                return Err(ui_text::tr!(
                    "post_processing.probes.the_probes_file_for_names_no",
                    field = field
                ));
            }
            history.probes = locations
                .iter()
                .map(|&location| ProbeSeries {
                    location,
                    values: Vec::new(),
                })
                .collect();
            active = (0..history.probes.len()).collect();
        }
        let Some((time, groups)) = parse_row(line) else {
            // A row cut off by a solver still writing it: keep what was read.
            continue;
        };
        // MON-06: a probe added or removed while the solver runs changes the row width from
        // the next step on (the file's header is not rewritten). With the controlDict's
        // current probe list the groups are matched to the series by location; without it an
        // added probe gets a series of its own (NaN before it existed, unknown location) and
        // a narrower row is skipped.
        if groups.len() != active.len() && !history.probes.is_empty() {
            match current {
                Some(points) if points.len() == groups.len() => {
                    let widths: Vec<usize> = groups.iter().map(Vec::len).collect();
                    active = remap_groups(history, points, &widths);
                }
                _ if groups.len() > history.probes.len()
                    && active.len() == history.probes.len() =>
                {
                    let earlier = history.times.len();
                    for group in &groups[history.probes.len()..] {
                        history.probes.push(ProbeSeries {
                            location: [f64::NAN; 3],
                            values: vec![vec![f64::NAN; group.len()]; earlier],
                        });
                    }
                    active = (0..history.probes.len()).collect();
                }
                _ => {}
            }
        }
        if groups.len() != active.len() {
            continue;
        }
        if history.times.last().is_some_and(|&last| time <= last) {
            continue;
        }
        history.times.push(time);
        let mut written = vec![false; history.probes.len()];
        for (&series, g) in active.iter().zip(groups) {
            written[series] = true;
            history.probes[series].values.push(g);
        }
        // A probe no longer in the case has no value from here on.
        for (series, _) in written.iter().enumerate().filter(|(_, &w)| !w) {
            let dims = history.probes[series].values.last().map_or(1, Vec::len);
            history.probes[series].values.push(vec![f64::NAN; dims]);
        }
    }
    Ok(())
}

/// The probes output folders (`postProcessing/<name>/`) of a case whose start-time folders hold
/// a file named `field`, sorted by name.
pub fn probe_sets(case_dir: &Path, field: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(case_dir.join("postProcessing")) else {
        return Vec::new();
    };
    let mut sets: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|set| !start_files(set, field).is_empty())
        .collect();
    sets.sort();
    sets
}

/// `set/<start time>/field` for each start-time folder, in time order.
pub(crate) fn start_files(set: &Path, field: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(set) else {
        return Vec::new();
    };
    let mut files: Vec<(f64, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let start: f64 = e.file_name().to_str()?.parse().ok()?;
            let file = e.path().join(field);
            file.is_file().then_some((start, file))
        })
        .collect();
    files.sort_by(|a, b| a.0.total_cmp(&b.0));
    files.into_iter().map(|(_, f)| f).collect()
}

/// Reads `field` from the probes set `set` (every start-time folder, in time order).
pub fn read_probe_set(set: &Path, field: &str) -> Result<ProbeHistory, String> {
    read_probe_set_with(set, field, None)
}

/// As [`read_probe_set`], with the probe locations the case lists now (see
/// [`parse_probes_with`]).
pub fn read_probe_set_with(
    set: &Path,
    field: &str,
    current: Option<&[[f64; 3]]>,
) -> Result<ProbeHistory, String> {
    let files = start_files(set, field);
    if files.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.probes.no_probes_output_for_was_found",
            field = field
        ));
    }
    let mut history = ProbeHistory {
        field: field.into(),
        times: Vec::new(),
        probes: Vec::new(),
    };
    for file in files {
        let text = std::fs::read_to_string(&file).map_err(|e| {
            ui_text::tr!(
                "post_processing.probes.a_probes_file_for_could_not",
                field = field,
                e = e
            )
        })?;
        append(&mut history, &text, current)?;
    }
    if history.times.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.probes.the_probes_output_for_has_no",
            field = field
        ));
    }
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALAR: &str = "# Probe 0 (0.0254 0.0253 0)\n# Probe 1 (0.0508 0.0253 0)\n\
                          #     Probe             0             1\n\
                          #      Time\n\
                          1e-05   1.5  -2\n2e-05 1.6 -2.5\n3e-05 1.7";

    #[test]
    fn scalar_probes_are_read_per_probe_and_a_cut_off_row_is_skipped() {
        let h = parse_probes("p", SCALAR).unwrap();
        assert_eq!(h.times, vec![1e-5, 2e-5]);
        assert_eq!(h.probes.len(), 2);
        assert_eq!(h.probes[1].location, [0.0508, 0.0253, 0.0]);
        assert_eq!(h.signal(0, None).unwrap(), vec![1.5, 1.6]);
        assert_eq!(h.signal(1, Some(2)).unwrap(), vec![-2.0, -2.5]);
        assert_eq!(h.signal(2, None), None);
    }

    #[test]
    fn vector_probes_give_components_and_magnitude() {
        let text = "# Probe 0 (1 2 3)\n# Time\n0.1 (3 4 0)\n0.2 (1 0 0)\n0.15 (9 9 9)\n";
        let h = parse_probes("U", text).unwrap();
        // 0.15 is not later than 0.2, so it is skipped.
        assert_eq!(h.times, vec![0.1, 0.2]);
        assert_eq!(h.signal(0, Some(0)).unwrap(), vec![3.0, 1.0]);
        assert_eq!(h.signal(0, None).unwrap(), vec![5.0, 1.0]);
    }

    #[test]
    fn a_file_without_probes_or_rows_names_the_fix() {
        assert!(parse_probes("p", "1 2\n")
            .unwrap_err()
            .contains("no probe locations"));
        assert!(parse_probes("p", "# Probe 0 (0 0 0)\n# Time\n")
            .unwrap_err()
            .contains("Run the case longer"));
    }

    #[test]
    fn restarted_runs_are_joined_in_time_order() {
        let dir = std::env::temp_dir().join(format!("orion-probes-{}", std::process::id()));
        let set = dir.join("postProcessing").join("probes");
        for (start, rows) in [("0", "0.1 1\n0.2 2\n0.3 3\n"), ("0.2", "0.3 30\n0.4 4\n")] {
            std::fs::create_dir_all(set.join(start)).unwrap();
            std::fs::write(
                set.join(start).join("p"),
                format!("# Probe 0 (0 0 0)\n# Time\n{rows}"),
            )
            .unwrap();
        }
        assert_eq!(probe_sets(&dir, "p"), vec![set.clone()]);
        let h = read_probe_set(&set, "p").unwrap();
        assert_eq!(h.times, vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(h.signal(0, None).unwrap(), vec![1.0, 2.0, 3.0, 4.0]);
        assert!(read_probe_set(&set, "U")
            .unwrap_err()
            .contains("Turn on probes"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// MON-06: a probe added mid-run widens the rows (the header keeps its probe lines): the
    /// new probe has no value before it and every probe keeps plotting; real OpenFOAM v2406
    /// does exactly this.
    #[test]
    fn a_probe_added_mid_run_gets_its_own_series_with_no_earlier_values() {
        let text =
            "# Probe 0 (1 0 0)\n# Probe 1 (2 0 0)\n# Time 0 1\n1 5 6\n2 4 5\n3 3 4 9\n4 2 3 8\n";
        let h = parse_probes("p", text).unwrap();
        assert_eq!(h.times, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(h.probes.len(), 3);
        assert_eq!(h.signal(0, None).unwrap(), vec![5.0, 4.0, 3.0, 2.0]);
        let added = h.signal(2, None).unwrap();
        assert!(added[0].is_nan() && added[1].is_nan());
        assert_eq!(&added[2..], &[9.0, 8.0]);
        assert!(h.probes[2].location[0].is_nan());
    }

    /// MON-06: a probe removed mid-run narrows the rows; with the case's current probe list the
    /// remaining probes keep their series and the removed one stops (NaN), instead of the plot
    /// freezing. A probe added again at the same place continues its series.
    #[test]
    fn a_probe_removed_mid_run_ends_its_series_and_the_others_keep_plotting() {
        let text = "# Probe 0 (1 0 0)\n# Probe 1 (2 0 0)\n# Probe 2 (3 0 0)\n# Time 0 1 2\n\
                    1 5 6 7\n2 4 5 6\n3 3 7\n4 2 6\n";
        // Probe 1 was removed after the second step.
        let now = [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
        let h = parse_probes_with("p", text, Some(&now)).unwrap();
        assert_eq!(h.times, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(h.probes.len(), 3);
        assert_eq!(h.signal(0, None).unwrap(), vec![5.0, 4.0, 3.0, 2.0]);
        let removed = h.signal(1, None).unwrap();
        assert_eq!(&removed[..2], &[6.0, 5.0]);
        assert!(removed[2].is_nan() && removed[3].is_nan());
        assert_eq!(h.signal(2, None).unwrap(), vec![7.0, 6.0, 7.0, 6.0]);
        // Without the list the narrow rows cannot be assigned, so they are skipped.
        assert_eq!(parse_probes("p", text).unwrap().times, vec![1.0, 2.0]);
    }

    /// With the current list an added probe also gets its location (the file does not say).
    #[test]
    fn a_probe_added_mid_run_gets_its_location_from_the_current_list() {
        let text = "# Probe 0 (1 0 0)\n# Time 0\n1 5\n2 4 9\n";
        let now = [[1.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
        let h = parse_probes_with("p", text, Some(&now)).unwrap();
        assert_eq!(h.probes[1].location, [4.0, 0.0, 0.0]);
        let added = h.signal(1, None).unwrap();
        assert!(added[0].is_nan());
        assert_eq!(added[1], 9.0);
    }

    /// MON-21: a one-probe row cut off inside its value is a row still being written; it must
    /// not plot as a smaller number.
    #[test]
    fn a_row_cut_off_inside_its_value_is_not_read_as_a_smaller_number() {
        let head = "# Probe 0 (0 0 0)\n# Time\n1 0.5\n2 0.25\n";
        let cut = parse_probes("p", &format!("{head}3 0.12")).unwrap();
        assert_eq!(cut.times, vec![1.0, 2.0]);
        let whole = parse_probes("p", &format!("{head}3 0.1234\n")).unwrap();
        assert_eq!(whole.probes[0].values.len(), 3);
    }
}
