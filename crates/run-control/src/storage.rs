//! REL-16: how much the stored time folders of a case take, and removing older intermediate
//! ones to get back under a limit the user sets.
//!
//! The first time folder (the initial conditions) and the latest valid one (the newest that is
//! not cut off, the one a resume starts from) are never removed. Only the times between them
//! are offered, oldest first, and removed from the case folder and from every `processor<N>`
//! folder alike.

use crate::session::time_dirs;
use std::path::Path;

/// One stored time: its folder name and its size across the case and processor folders.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredTime {
    pub name: String,
    pub value: f64,
    pub bytes: u64,
}

/// The stored times of a case, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Storage {
    pub times: Vec<StoredTime>,
}

fn folder_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let path = e.path();
            if path.is_dir() {
                folder_bytes(&path)
            } else {
                e.metadata().map(|m| m.len()).unwrap_or(0)
            }
        })
        .sum()
}

pub(crate) fn processor_dirs(case_dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(case_dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix("processor"))
                    .is_some_and(|rest| {
                        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
                    })
        })
        .collect();
    out.sort();
    out
}

impl Storage {
    /// Reads the time folders of `case_dir` and of its `processor<N>` folders.
    pub fn read(case_dir: &Path) -> Self {
        let mut roots = vec![case_dir.to_path_buf()];
        roots.extend(processor_dirs(case_dir));
        let mut times: Vec<StoredTime> = Vec::new();
        for root in &roots {
            for (value, name) in time_dirs(root) {
                let bytes = folder_bytes(&root.join(&name));
                match times.iter_mut().find(|t| t.name == name) {
                    Some(t) => t.bytes += bytes,
                    None => times.push(StoredTime { name, value, bytes }),
                }
            }
        }
        times.sort_by(|a, b| a.value.total_cmp(&b.value));
        Self { times }
    }

    pub fn total_bytes(&self) -> u64 {
        self.times.iter().map(|t| t.bytes).sum()
    }

    /// The times that may be removed: every one after the first and before the latest valid
    /// one, oldest first. `latest_valid` is the name of the newest whole time (see
    /// `latest_valid_time`).
    pub fn removable(&self, latest_valid: Option<&str>) -> Vec<&StoredTime> {
        let Some(first) = self.times.first() else {
            return Vec::new();
        };
        let latest_value = latest_valid
            .and_then(|name| self.times.iter().find(|t| t.name == name))
            .map(|t| t.value);
        self.times
            .iter()
            .filter(|t| t.name != first.name)
            .filter(|t| latest_value.is_some_and(|latest| t.value < latest))
            .collect()
    }

    /// The oldest removable times whose removal brings the total under `limit_bytes` (all of
    /// them when even that is not enough). Empty when the total is already under the limit.
    pub fn removal_plan(&self, limit_bytes: u64, latest_valid: Option<&str>) -> Vec<String> {
        let mut total = self.total_bytes();
        let mut plan = Vec::new();
        for t in self.removable(latest_valid) {
            if total <= limit_bytes {
                break;
            }
            total = total.saturating_sub(t.bytes);
            plan.push(t.name.clone());
        }
        plan
    }
}

/// The newest time at the case root (or, for a run not yet reconstructed, in `processor0`)
/// that is not cut off — the one a resume starts from.
pub fn latest_valid_time(case_dir: &Path) -> Option<String> {
    let mut roots = vec![case_dir.to_path_buf()];
    roots.extend(processor_dirs(case_dir).into_iter().take(1));
    let mut best: Option<(f64, String)> = None;
    for root in &roots {
        let mut times = time_dirs(root);
        times.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some((value, name)) = times
            .into_iter()
            .find(|(_, name)| !crate::session::time_is_cut_off(root, name))
        {
            if best.as_ref().is_none_or(|(b, _)| value > *b) {
                best = Some((value, name));
            }
        }
    }
    best.map(|(_, name)| name)
}

/// Removes the time folders named in `names` from the case folder and every processor folder.
/// Returns the bytes freed.
pub fn remove_times(case_dir: &Path, names: &[String]) -> std::io::Result<u64> {
    let mut roots = vec![case_dir.to_path_buf()];
    roots.extend(processor_dirs(case_dir));
    let mut freed = 0;
    for name in names {
        // Only a plain time folder name, never a path.
        if name.parse::<f64>().is_err() || name.contains(['/', '\\']) {
            continue;
        }
        for root in &roots {
            let dir = root.join(name);
            if dir.is_dir() {
                freed += folder_bytes(&dir);
                std::fs::remove_dir_all(&dir)?;
            }
        }
    }
    Ok(freed)
}

/// "12.3 GB", "450 MB", "4 KB".
pub fn gb_text(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        ui_text::tr!("run_control.storage.gb", b = format!("{:.1}", b / 1e9))
    } else if b >= 1e6 {
        ui_text::tr!("run_control.storage.mb", b = format!("{:.0}", b / 1e6))
    } else {
        ui_text::tr!(
            "run_control.storage.kb",
            ceil = format!("{:.0}", (b / 1e3).ceil())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, len: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; len]).unwrap();
    }

    /// REL-16: with a limit, the removal keeps the first and the latest valid time and removes
    /// only older intermediate ones (from the case and processor folders), oldest first, just
    /// enough to get under the limit. A cut-off newest time is not the latest valid one.
    #[test]
    fn test_rel_16_removal_keeps_the_first_and_latest_valid_time() {
        let case = std::env::temp_dir().join(format!("orion-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        for t in ["0", "100", "200", "300", "400"] {
            write(&case.join(t).join("U"), 1000);
            write(&case.join("processor0").join(t).join("U"), 500);
        }
        // Time 500 was cut off: a FoamFile header with no closing line.
        std::fs::create_dir_all(case.join("500")).unwrap();
        std::fs::write(
            case.join("500/U"),
            "FoamFile\n{\n}\ninternalField nonuniform 3(1",
        )
        .unwrap();
        let storage = Storage::read(&case);
        let names: Vec<&str> = storage.times.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["0", "100", "200", "300", "400", "500"]);
        assert_eq!(storage.times[1].bytes, 1500);
        let latest = latest_valid_time(&case);
        assert_eq!(latest.as_deref(), Some("400"));
        let removable: Vec<&str> = storage
            .removable(latest.as_deref())
            .iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(removable, ["100", "200", "300"]);
        // A limit that needs two of them gone takes the two oldest.
        let total = storage.total_bytes();
        let plan = storage.removal_plan(total - 2000, latest.as_deref());
        assert_eq!(plan, ["100", "200"]);
        assert_eq!(remove_times(&case, &plan).unwrap(), 3000);
        for kept in ["0", "300", "400", "500", "processor0/0", "processor0/400"] {
            assert!(case.join(kept).is_dir(), "{kept}");
        }
        for gone in ["100", "200", "processor0/100", "processor0/200"] {
            assert!(!case.join(gone).exists(), "{gone}");
        }
        // Under the limit: nothing to remove. A limit nothing can meet: every intermediate.
        let storage = Storage::read(&case);
        assert!(storage.removal_plan(u64::MAX, latest.as_deref()).is_empty());
        assert_eq!(storage.removal_plan(0, latest.as_deref()), ["300"]);
        assert_eq!(gb_text(12_345_000_000), "12.3 GB");
        assert_eq!(gb_text(450_000_000), "450 MB");
        assert_eq!(gb_text(3_500), "4 KB");
        let _ = std::fs::remove_dir_all(&case);
    }
}
