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
fn parse_row(line: &str) -> Option<(f64, Vec<Vec<f64>>)> {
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
    let mut history = ProbeHistory {
        field: field.into(),
        times: Vec::new(),
        probes: Vec::new(),
    };
    append(&mut history, text)?;
    if history.times.is_empty() {
        return Err(format!(
            "the probes file for {field} has no data rows. Run the case longer, then try again"
        ));
    }
    Ok(history)
}

fn append(history: &mut ProbeHistory, text: &str) -> Result<(), String> {
    let field = history.field.clone();
    let mut locations = Vec::new();
    for line in text.lines() {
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
                return Err(format!(
                    "the probes file for {field} names no probe locations; is it a probes \
                     output?"
                ));
            }
            history.probes = locations
                .iter()
                .map(|&location| ProbeSeries {
                    location,
                    values: Vec::new(),
                })
                .collect();
        }
        let Some((time, groups)) = parse_row(line) else {
            // A row cut off by a solver still writing it: keep what was read.
            continue;
        };
        // MON-06: a probe added while the solver runs widens the rows from the next step on
        // (the file's header is not rewritten). It gets a series of its own, with no value
        // (NaN) for the times before it existed and an unknown location.
        if groups.len() > history.probes.len() && !history.probes.is_empty() {
            let earlier = history.times.len();
            for group in &groups[history.probes.len()..] {
                history.probes.push(ProbeSeries {
                    location: [f64::NAN; 3],
                    values: vec![vec![f64::NAN; group.len()]; earlier],
                });
            }
        }
        if groups.len() != history.probes.len() {
            continue;
        }
        if history.times.last().is_some_and(|&last| time <= last) {
            continue;
        }
        history.times.push(time);
        for (series, g) in history.probes.iter_mut().zip(groups) {
            series.values.push(g);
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
fn start_files(set: &Path, field: &str) -> Vec<PathBuf> {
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
    let files = start_files(set, field);
    if files.is_empty() {
        return Err(format!(
            "no probes output for {field} was found. Turn on probes in Case Setup and run the \
             case"
        ));
    }
    let mut history = ProbeHistory {
        field: field.into(),
        times: Vec::new(),
        probes: Vec::new(),
    };
    for file in files {
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("a probes file for {field} could not be read ({e}). Try again"))?;
        append(&mut history, &text)?;
    }
    if history.times.is_empty() {
        return Err(format!(
            "the probes output for {field} has no data rows. Run the case longer, then try again"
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
}
