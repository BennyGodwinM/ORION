//! Small helpers shared by the validation case writers: the dictionary header, the file writer,
//! and the readers for the `internalField` lists and per-patch `value` lists OpenFOAM writes.

use std::path::Path;

/// The standard `FoamFile` header.
pub fn header(class: &str, object: &str) -> String {
    format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
    )
}

/// Writes `rel` under `dir` with the header, creating folders. Errors name the file and the fix.
pub fn write(dir: &Path, rel: &str, class: &str, body: &str) -> Result<(), String> {
    let path = dir.join(rel);
    let object = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "meshing.case_io.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, format!("{}{body}", header(class, &object))).map_err(|e| {
        ui_text::tr!(
            "meshing.case_io.could_not_write_choose_a_folder",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// Writes `rel` under `dir` exactly as given (no dictionary header), creating folders: for STL
/// surfaces and other non-dictionary files.
pub fn write_raw(dir: &Path, rel: &str, text: &str) -> Result<(), String> {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            ui_text::tr!(
                "meshing.case_io.could_not_create_the_folder_for",
                rel = rel,
                kind = e.kind()
            )
        })?;
    }
    std::fs::write(&path, text).map_err(|e| {
        ui_text::tr!(
            "meshing.case_io.could_not_write_choose_a_folder",
            rel = rel,
            kind = e.kind()
        )
    })
}

/// The newest time folder of a solved case (the largest numeric folder name).
pub fn latest_time(dir: &Path) -> Result<String, String> {
    std::fs::read_dir(dir)
        .map_err(|e| {
            ui_text::tr!(
                "meshing.case_io.could_not_read_the_case_folder",
                kind = e.kind()
            )
        })?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().map(|t| (t, n))
        })
        .filter(|(t, _)| *t > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n)
        .ok_or_else(|| ui_text::tr!("meshing.case_io.the_case_has_no_solved_time").to_string())
}

/// Reads `time/name` of a case.
pub fn read_field(dir: &Path, time: &str, name: &str) -> Result<String, String> {
    std::fs::read_to_string(dir.join(time).join(name)).map_err(|_| {
        ui_text::tr!(
            "meshing.case_io.the_case_has_no_run_the",
            time = time,
            name = name
        )
    })
}

/// Expansion ratio (last cell over first) of `n` cells starting at `first` that fill `total`.
pub fn expansion_ratio(first: f64, total: f64, n: u32) -> f64 {
    if n < 2 || first * n as f64 >= total {
        return 1.0;
    }
    // Sum of a geometric series first * (r^n - 1)/(r - 1) = total, by bisection on r.
    let sum = |r: f64| first * (r.powi(n as i32) - 1.0) / (r - 1.0);
    let (mut lo, mut hi) = (1.0 + 1e-9, 2.0);
    while sum(hi) < total {
        hi *= 2.0;
    }
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if sum(mid) < total {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let r = 0.5 * (lo + hi);
    r.powi(n as i32 - 1)
}

/// Cell widths of `n` cells over `len` with a last-over-first expansion ratio (blockMesh's
/// `simpleGrading` for one direction), first cell first.
pub fn graded_widths(len: f64, n: u32, expansion: f64) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 || (expansion - 1.0).abs() < 1e-12 {
        return vec![len / n as f64; n as usize];
    }
    let q = expansion.powf(1.0 / (n as f64 - 1.0));
    let first = len * (q - 1.0) / (q.powi(n as i32) - 1.0);
    (0..n).map(|i| first * q.powi(i as i32)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansion_ratio_fills_the_height() {
        let n = 60;
        let ratio = expansion_ratio(3e-5, 0.4, n);
        let r = ratio.powf(1.0 / (n as f64 - 1.0));
        let total = 3e-5 * (r.powi(n as i32) - 1.0) / (r - 1.0);
        assert!((total - 0.4).abs() < 1e-6, "{total}");
        assert_eq!(expansion_ratio(1.0, 1.0, 5), 1.0);
    }

    #[test]
    fn graded_widths_sum_to_the_length_and_keep_the_ratio() {
        let w = graded_widths(10.0, 40, 8.0);
        assert!((w.iter().sum::<f64>() - 10.0).abs() < 1e-9);
        assert!((w[39] / w[0] - 8.0).abs() < 1e-9);
        assert_eq!(graded_widths(3.0, 3, 1.0), vec![1.0, 1.0, 1.0]);
    }

    #[test]
    fn latest_time_picks_the_largest_numeric_folder() {
        let dir = std::env::temp_dir().join(format!("orion-case-io-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        for n in ["0", "100", "1200", "constant"] {
            std::fs::create_dir_all(dir.join(n)).unwrap();
        }
        assert_eq!(latest_time(&dir).unwrap(), "1200");
        std::fs::remove_dir_all(&dir).ok();
        assert!(latest_time(&dir).is_err());
    }
}
