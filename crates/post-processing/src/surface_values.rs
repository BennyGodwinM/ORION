//! MON-06: reads `surfaceFieldValue` function-object output (`postProcessing/<name>/<start
//! time>/surfaceFieldValue.dat`), such as the area average of p and U on a patch that the case
//! writer asks for, into one value history per column.
//!
//! The file starts with `# Region type : patch outlet` style comment lines, then a header
//! `# Time <tab> areaAverage(p) <tab> areaAverage(U)`, then one row per time: the time and each
//! column's value (a number, or `(x y z)`). A run restarted from a later time writes a new
//! start-time folder: the folders are read in time order and a row whose time is not later
//! than the last one kept is skipped, as for probes.

use crate::probes::{parse_row, start_files};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "surfaceFieldValue.dat";

/// One column: an operation on a field over the region, at every time.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceColumn {
    /// The field, e.g. `p`.
    pub field: String,
    /// The operation, e.g. `areaAverage`.
    pub operation: String,
    /// One value per time; a vector has three components.
    pub values: Vec<Vec<f64>>,
}

impl SurfaceColumn {
    /// The scalar, or the vector's magnitude, at each time.
    pub fn signal(&self) -> Vec<f64> {
        self.values
            .iter()
            .map(|v| match v.len() {
                1 => v[0],
                _ => v.iter().map(|x| x * x).sum::<f64>().sqrt(),
            })
            .collect()
    }

    /// The legend name: `p` for a scalar, `|U|` for a vector.
    pub fn label(&self) -> String {
        let vector = self.values.first().is_some_and(|v| v.len() > 1);
        if vector {
            format!("|{}|", self.field)
        } else {
            self.field.clone()
        }
    }
}

/// A `surfaceFieldValue` output: the region it describes, the times and the columns.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceHistory {
    /// The function object's folder name, e.g. `surfaceAverage_outlet`.
    pub name: String,
    /// The region line of the header, e.g. `patch outlet`.
    pub region: String,
    pub times: Vec<f64>,
    pub columns: Vec<SurfaceColumn>,
}

/// `operation(field)` split into its two names.
fn column_names(token: &str) -> Option<(String, String)> {
    let (operation, rest) = token.split_once('(')?;
    let field = rest.strip_suffix(')')?;
    (!operation.is_empty() && !field.is_empty()).then(|| (operation.to_string(), field.to_string()))
}

fn append(history: &mut SurfaceHistory, text: &str) -> Result<(), String> {
    let name = history.name.clone();
    for line in crate::foam_files::complete_lines(text).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim();
            if let Some(region) = rest.strip_prefix("Region type :") {
                history.region = region.trim().to_string();
            } else if let Some(names) = rest.strip_prefix("Time") {
                if history.columns.is_empty() {
                    history.columns = names
                        .split_whitespace()
                        .filter_map(column_names)
                        .map(|(operation, field)| SurfaceColumn {
                            field,
                            operation,
                            values: Vec::new(),
                        })
                        .collect();
                }
            }
            continue;
        }
        if history.columns.is_empty() {
            return Err(ui_text::tr!(
                "post_processing.surface_values.the_surface_values_file_for_has",
                name = name
            ));
        }
        let Some((time, groups)) = parse_row(line) else {
            // A row cut off by a solver still writing it: keep what was read.
            continue;
        };
        if groups.len() != history.columns.len() {
            continue;
        }
        if history.times.last().is_some_and(|&last| time <= last) {
            continue;
        }
        history.times.push(time);
        for (column, g) in history.columns.iter_mut().zip(groups) {
            column.values.push(g);
        }
    }
    Ok(())
}

/// Parses one file's text; `name` names the history.
pub fn parse_surface_values(name: &str, text: &str) -> Result<SurfaceHistory, String> {
    let mut history = SurfaceHistory {
        name: name.into(),
        region: String::new(),
        times: Vec::new(),
        columns: Vec::new(),
    };
    append(&mut history, text)?;
    if history.times.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.surface_values.the_surface_values_file_for_has_2",
            name = name
        ));
    }
    Ok(history)
}

/// The function-object folders (`postProcessing/<name>/`) of a case that hold a
/// `surfaceFieldValue.dat`, sorted by name.
pub fn surface_value_sets(case_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(case_dir.join("postProcessing")) else {
        return Vec::new();
    };
    let mut sets: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|set| !start_files(set, FILE_NAME).is_empty())
        .collect();
    sets.sort();
    sets
}

/// Reads the output folder `set` (every start-time folder, in time order).
pub fn read_surface_values(set: &Path) -> Result<SurfaceHistory, String> {
    let name = set
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let files = start_files(set, FILE_NAME);
    if files.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.surface_values.no_surface_values_were_found_for",
            name = name
        ));
    }
    let mut history = SurfaceHistory {
        name: name.clone(),
        region: String::new(),
        times: Vec::new(),
        columns: Vec::new(),
    };
    for file in files {
        let text = std::fs::read_to_string(&file).map_err(|e| {
            ui_text::tr!(
                "post_processing.surface_values.a_surface_values_file_for_could",
                name = name,
                e = e
            )
        })?;
        append(&mut history, &text)?;
    }
    if history.times.is_empty() {
        return Err(ui_text::tr!(
            "post_processing.surface_values.the_surface_values_for_have_no",
            name = name
        ));
    }
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What real OpenFOAM v2406 wrote for pitzDaily's outlet (tabs as written).
    const REAL: &str = "# Region type : patch outlet\n# Faces       : 57\n\
        # Area        : 3.320000e-05\n# Scale factor: 1.000000e+00\n\
        # Time        \tareaAverage(p)\tareaAverage(U)\n\
        1             \t0.000000e+00\t(7.490758e+00 -4.435247e-04 8.845405e-18)\n\
        2             \t1.500000e+00\t(7.671677e+00 8.336084e-02 1.046796e-17)\n\
        3             \t2.5e+00\t(7.7";

    #[test]
    fn real_layout_gives_one_column_per_field_and_skips_a_cut_off_row() {
        let h = parse_surface_values("surfaceAverage_outlet", REAL).unwrap();
        assert_eq!(h.region, "patch outlet");
        assert_eq!(h.times, vec![1.0, 2.0]);
        assert_eq!(h.columns.len(), 2);
        assert_eq!(h.columns[0].field, "p");
        assert_eq!(h.columns[0].operation, "areaAverage");
        assert_eq!(h.columns[0].label(), "p");
        assert_eq!(h.columns[0].signal(), vec![0.0, 1.5]);
        assert_eq!(h.columns[1].label(), "|U|");
        let mag = h.columns[1].signal();
        assert!((mag[0] - 7.490758).abs() < 1e-6, "{mag:?}");
    }

    #[test]
    fn a_file_without_a_header_or_rows_names_the_fix() {
        assert!(parse_surface_values("x", "1 2\n")
            .unwrap_err()
            .contains("no column header"));
        assert!(parse_surface_values("x", "# Time areaAverage(p)\n")
            .unwrap_err()
            .contains("Run the case longer"));
    }

    #[test]
    fn restarted_runs_are_joined_and_sets_are_found_by_their_file() {
        let dir = std::env::temp_dir().join(format!("orion-surf-{}", std::process::id()));
        let set = dir.join("postProcessing").join("surfaceAverage_outlet");
        for (start, rows) in [("0", "1 5\n2 6\n3 7\n"), ("2", "3 70\n4 8\n")] {
            std::fs::create_dir_all(set.join(start)).unwrap();
            std::fs::write(
                set.join(start).join(FILE_NAME),
                format!("# Region type : patch outlet\n# Time areaAverage(p)\n{rows}"),
            )
            .unwrap();
        }
        std::fs::create_dir_all(dir.join("postProcessing/other/0")).unwrap();
        assert_eq!(surface_value_sets(&dir), vec![set.clone()]);
        let h = read_surface_values(&set).unwrap();
        assert_eq!(h.times, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(h.columns[0].signal(), vec![5.0, 6.0, 7.0, 8.0]);
        assert_eq!(h.name, "surfaceAverage_outlet");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// MON-21: a one-value row cut off inside its number (`0.12` of `0.1234`) is a row still
    /// being written, not a point at 0.12.
    #[test]
    fn a_row_cut_off_inside_its_value_is_not_read_as_a_smaller_number() {
        let text = "# Time \tareaAverage(p)\n1 \t0.5\n2 \t0.25\n3 \t0.12";
        let h = parse_surface_values("s", text).unwrap();
        assert_eq!(h.times, vec![1.0, 2.0]);
        let whole = parse_surface_values("s", &format!("{text}34\n")).unwrap();
        assert_eq!(whole.columns[0].signal(), vec![0.5, 0.25, 0.1234]);
    }
}
