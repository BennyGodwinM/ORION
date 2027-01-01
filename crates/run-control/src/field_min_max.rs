//! MON-07: the minimum and maximum of every field, read from the `fieldMinMax` function object
//! the case writer adds (`case_writer::function_objects`), as the solver writes it.
//!
//! The output is `postProcessing/<name>/<startTime>/fieldMinMax.dat`, one row per field and
//! time. OpenFOAM v2406 writes
//!
//! ```text
//! # Time          field           min             location(min)   max             location(max)
//! 1               p               0.000000e+00  (2.9e-01 -1.6e-02 0)  7.465363e+02  (-1.9e-02 4.8e-04 0)
//! ```
//!
//! With `location no` (what the case writer asks for) v2406 writes one row per time instead:
//! `# Time min(U) max(U) min(p) max(p)` (a `Layout::Wide` file; the header line says which
//! layout follows). A vector field is written by its magnitude, and plotted under its own name
//! (`U`). `FieldMinMaxTail` reads only the bytes added
//! since the last poll, and only whole lines.

use std::path::{Path, PathBuf};

/// One row: a field's range at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldRange {
    pub time: f64,
    pub field: String,
    pub min: f64,
    pub max: f64,
}

/// How the file's rows are laid out, from its `# Time …` header line.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Layout {
    /// One row per field and time: `time field min [location] max [location]`.
    #[default]
    Long,
    /// One row per time: `time` then each column named `min(<field>)` or `max(<field>)` (what
    /// OpenFOAM v2406 writes with `location no`).
    Wide(Vec<(String, bool)>),
}

impl Layout {
    fn from_header(line: &str) -> Option<Self> {
        let names: Vec<&str> = line
            .trim_start()
            .strip_prefix('#')?
            .split_whitespace()
            .collect();
        // not-ui-text: matched against the fieldMinMax file header
        if names.first() != Some(&"Time") {
            return None;
        }
        if names.contains(&"field") {
            return Some(Self::Long);
        }
        let columns: Vec<(String, bool)> = names[1..]
            .iter()
            .filter_map(|n| {
                let (is_min, rest) = match n.strip_prefix("min(") {
                    Some(rest) => (true, rest),
                    None => (false, n.strip_prefix("max(")?),
                };
                Some((rest.strip_suffix(')')?.to_string(), is_min))
            })
            .collect();
        (columns.len() == names.len() - 1 && !columns.is_empty()).then_some(Self::Wide(columns))
    }
}

/// A vector field is reported by its magnitude, as `mag(U)`: plotted as `U`.
fn plain_name(field: &str) -> String {
    field
        .strip_prefix("mag(")
        .and_then(|f| f.strip_suffix(')'))
        .unwrap_or(field)
        .to_string()
}

/// The data rows in `text`, read with `layout` (updated by any header line met on the way); a
/// line that is not a complete row (a comment, a short line) is skipped. In the long layout the
/// `( x y z )` location groups are dropped wherever they are.
pub fn parse_rows(text: &str, layout: &mut Layout) -> Vec<FieldRange> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') {
            if let Some(found) = Layout::from_header(line) {
                *layout = found;
            }
            continue;
        }
        let mut plain = String::new();
        let mut depth = 0usize;
        for c in line.chars() {
            match c {
                '(' if plain.ends_with(['\t', ' ']) || plain.is_empty() || depth > 0 => depth += 1,
                ')' if depth > 0 => depth -= 1,
                _ if depth > 0 => {}
                _ => plain.push(c),
            }
        }
        let cols: Vec<&str> = plain.split_whitespace().collect();
        match layout {
            Layout::Long => {
                let [time, field, min, max] = cols[..] else {
                    continue;
                };
                let (Ok(time), Ok(min), Ok(max)) = (time.parse(), min.parse(), max.parse()) else {
                    continue;
                };
                rows.push(FieldRange {
                    time,
                    field: plain_name(field),
                    min,
                    max,
                });
            }
            Layout::Wide(columns) => {
                let Some(time) = cols.first().and_then(|t| t.parse::<f64>().ok()) else {
                    continue;
                };
                if cols.len() != columns.len() + 1 {
                    continue;
                }
                let mut ranges: Vec<FieldRange> = Vec::new();
                for ((field, is_min), value) in columns.iter().zip(&cols[1..]) {
                    let Ok(value) = value.parse::<f64>() else {
                        continue;
                    };
                    let at = match ranges.iter().position(|r| r.field == *field) {
                        Some(at) => at,
                        None => {
                            ranges.push(FieldRange {
                                time,
                                field: field.clone(),
                                min: f64::NAN,
                                max: f64::NAN,
                            });
                            ranges.len() - 1
                        }
                    };
                    if *is_min {
                        ranges[at].min = value;
                    } else {
                        ranges[at].max = value;
                    }
                }
                rows.extend(
                    ranges
                        .into_iter()
                        .filter(|r| r.min.is_finite() && r.max.is_finite()),
                );
            }
        }
    }
    rows
}

/// Every `fieldMinMax*.dat` file under `case_dir/postProcessing`, with its length and time of
/// last change.
fn candidates(case_dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64, Option<std::time::SystemTime>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("fieldMinMax") && n.ends_with(".dat"))
            {
                let meta = entry.metadata().ok();
                out.push((
                    path,
                    meta.as_ref().map_or(0, |m| m.len()),
                    meta.and_then(|m| m.modified().ok()),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(&case_dir.join("postProcessing"), &mut out);
    out
}

/// What one poll found.
#[derive(Clone, Debug, PartialEq)]
pub enum RangeUpdate {
    /// Rows after the ones already seen.
    Appended(Vec<FieldRange>),
    /// The file was rewritten: these are all of its rows, replacing every earlier one.
    Reset(Vec<FieldRange>),
}

/// An incremental tail of the newest `fieldMinMax` file. The `postProcessing` tree is searched
/// on the first poll and then every `SEARCH_EVERY_POLLS` polls until a file is found.
#[derive(Debug, Default)]
pub struct FieldMinMaxTail {
    path: Option<PathBuf>,
    offset: u64,
    partial: String,
    polls_since_search: u32,
    /// Files (with their length) that an earlier run left; one still at that length is ignored.
    stale: Vec<(PathBuf, u64)>,
    layout: Layout,
}

impl FieldMinMaxTail {
    pub const SEARCH_EVERY_POLLS: u32 = 20;

    /// A tail for a run about to start in `case_dir`: the files already there are an earlier
    /// run's and are ignored unless they grow.
    pub fn ignoring_existing(case_dir: &Path) -> Self {
        Self {
            stale: candidates(case_dir)
                .into_iter()
                .map(|(p, len, _)| (p, len))
                .collect(),
            ..Self::default()
        }
    }

    pub fn poll(&mut self, case_dir: &Path) -> RangeUpdate {
        use std::io::{Read, Seek, SeekFrom};
        let none = RangeUpdate::Appended(Vec::new());
        if self.path.is_none() {
            if self.polls_since_search > 0 && self.polls_since_search < Self::SEARCH_EVERY_POLLS {
                self.polls_since_search += 1;
                return none;
            }
            self.polls_since_search = 1;
            let stale = &self.stale;
            self.path = candidates(case_dir)
                .into_iter()
                .filter(|(p, len, _)| !stale.iter().any(|(sp, sl)| sp == p && sl == len))
                .max_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)))
                .map(|(p, _, _)| p);
        }
        let Some(path) = self.path.clone() else {
            return none;
        };
        let Ok(mut file) = std::fs::File::open(&path) else {
            return none;
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let reset = len < self.offset;
        if reset {
            self.offset = 0;
            self.partial.clear();
            self.layout = Layout::default();
        }
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return none;
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return none;
        }
        self.offset += bytes.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&bytes));
        let complete_len = self.partial.rfind('\n').map_or(0, |i| i + 1);
        let complete: String = self.partial.drain(..complete_len).collect();
        let rows = parse_rows(&complete, &mut self.layout);
        if reset {
            RangeUpdate::Reset(rows)
        } else {
            RangeUpdate::Appended(rows)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = "# Field minima and maxima\n\
# Time        \tfield         \tmin           \tlocation(min) \tmax           \tlocation(max) \n\
1             \tmag(U)        \t0.000000e+00\t(-1.980858e-02 2.540000e-02 0.000000e+00)\t1.635071e+01\t(-1.138286e-02 1.409183e-02 -1.333254e-20)\n\
1             \tp             \t-4.5\t(2.900000e-01 -1.629259e-02 0.000000e+00)\t7.465363e+02\t(-1.980858e-02 4.897030e-04 -3.186624e-20)\n";

    #[test]
    fn rows_with_locations_give_each_fields_range() {
        let rows = parse_rows(REAL, &mut Layout::default());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].field, "U", "a vector is read by its magnitude");
        assert_eq!(rows[1].min, -4.5);
        assert_eq!(rows[1].max, 746.5363);
        assert_eq!(rows[1].time, 1.0);
    }

    /// What v2406 wrote with `location no` in a real run (pitzDaily): one row per time.
    #[test]
    fn the_wide_layout_gives_each_fields_range_per_time() {
        let text = "# Field minima and maxima\n# Time        \tmin(U)        \tmax(U)        \tmin(p)        \tmax(p)        \n\
1             \t0.000000e+00\t1.635071e+01\t-3.5\t7.465363e+02\n2\t0\t14.1\t-1\t100\n";
        let rows = parse_rows(text, &mut Layout::default());
        assert_eq!(rows.len(), 4);
        assert_eq!(
            (rows[0].field.as_str(), rows[0].time, rows[0].max),
            ("U", 1.0, 16.35071)
        );
        assert_eq!(
            (rows[1].field.as_str(), rows[1].min, rows[1].max),
            ("p", -3.5, 746.5363)
        );
        assert_eq!(rows[3].time, 2.0);
    }

    #[test]
    fn rows_without_locations_and_odd_lines_are_read_or_skipped() {
        let text = "# Time field min max\n2\tp\t-1\t3\nnot a row\n3 p 1e-3\n4\tk\t0\t0.5";
        let rows = parse_rows(text, &mut Layout::default());
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].time, rows[0].max), (2.0, 3.0));
        assert_eq!(rows[1].field, "k");
    }

    #[test]
    fn the_tail_reads_only_whole_new_lines_and_ignores_an_earlier_runs_file() {
        let dir = std::env::temp_dir().join(format!("orion_fmm_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = dir.join("postProcessing/fieldMinMax1/0");
        std::fs::create_dir_all(&out).unwrap();
        let file = out.join("fieldMinMax.dat");
        std::fs::write(&file, "1\tp\t0\t5\n").unwrap();
        let mut stale = FieldMinMaxTail::ignoring_existing(&dir);
        assert_eq!(stale.poll(&dir), RangeUpdate::Appended(vec![]));
        let mut tail = FieldMinMaxTail::default();
        let RangeUpdate::Appended(rows) = tail.poll(&dir) else {
            panic!()
        };
        assert_eq!(rows.len(), 1);
        std::fs::write(&file, "1\tp\t0\t5\n2\tp\t0\t6\n3\tp\t0").unwrap();
        let RangeUpdate::Appended(rows) = tail.poll(&dir) else {
            panic!()
        };
        assert_eq!(rows.len(), 1, "the half-written last line waits");
        std::fs::write(&file, "1\tp\t0\t5\n2\tp\t0\t6\n3\tp\t0\t7\n").unwrap();
        let RangeUpdate::Appended(rows) = tail.poll(&dir) else {
            panic!()
        };
        assert_eq!((rows.len(), rows[0].max), (1, 7.0));
        std::fs::write(&file, "1\tp\t0\t1\n").unwrap();
        assert!(matches!(tail.poll(&dir), RangeUpdate::Reset(r) if r.len() == 1));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
