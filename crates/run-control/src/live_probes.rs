//! MON-06: add and remove probes while the solver runs. The probe points live in the
//! `probes` function object of `system/controlDict`; the edit is written there (whole-file
//! replace, as RUN-08 does) with `runTimeModifiable` on, and the solver takes it up when it
//! re-reads the file. Points are in metres, the solver's own unit.

use crate::sweep::set_top_level_entry;
use case_writer::function_objects::{probe_points_in, with_probe_points};
use std::path::Path;

/// A probe point as typed: three numbers separated by spaces, commas or semicolons, optionally
/// in brackets. `Err` names the problem and the fix.
pub fn parse_point(text: &str) -> Result<[f64; 3], String> {
    let cleaned = text.replace(['(', ')', ',', ';'], " ");
    let numbers: Vec<&str> = cleaned.split_whitespace().collect();
    if numbers.len() != 3 {
        return Err(ui_text::tr!(
            "run_control.live_probes.is_not_a_probe_point_type",
            text = text.trim()
        ));
    }
    let mut point = [0.0; 3];
    for (slot, n) in point.iter_mut().zip(numbers) {
        *slot = n
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                ui_text::tr!("run_control.live_probes.is_not_a_number_type_the", n = n)
            })?;
    }
    Ok(point)
}

/// The probe points in the case's `controlDict` (empty when it has none).
pub fn probe_points(case_dir: &Path) -> Vec<[f64; 3]> {
    std::fs::read_to_string(case_dir.join("system/controlDict"))
        .ok()
        .and_then(|text| probe_points_in(&text))
        .unwrap_or_default()
}

fn set_points(case_dir: &Path, points: &[[f64; 3]]) -> Result<(), String> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        ui_text::tr!(
            "run_control.live_probes.the_case_s_system_controldict_could",
            e = e
        )
    })?;
    let mut new = with_probe_points(&text, points);
    if let Some(updated) = set_top_level_entry(&new, "runTimeModifiable", "true") {
        new = updated;
    } else {
        if !new.ends_with('\n') {
            new.push('\n');
        }
        new.push_str("runTimeModifiable true;\n");
    }
    if new != text {
        project_store::atomic_write::atomic_write(&path, new.as_bytes()).map_err(|e| {
            ui_text::tr!(
                "run_control.live_probes.the_probe_change_could_not_be",
                e = e
            )
        })?;
    }
    Ok(())
}

/// Adds the typed point to the case's probes; returns the points now set.
pub fn add_probe(case_dir: &Path, text: &str) -> Result<Vec<[f64; 3]>, String> {
    let point = parse_point(text)?;
    let mut points = probe_points(case_dir);
    if points.contains(&point) {
        return Err(
            ui_text::tr!("run_control.live_probes.that_point_is_already_a_probe").to_string(),
        );
    }
    points.push(point);
    set_points(case_dir, &points)?;
    Ok(points)
}

/// Removes probe `index` (its position in the list); returns the points now set.
pub fn remove_probe(case_dir: &Path, index: usize) -> Result<Vec<[f64; 3]>, String> {
    let mut points = probe_points(case_dir);
    if index >= points.len() {
        return Err(ui_text::tr!("run_control.live_probes.that_probe_is_no_longer_in").to_string());
    }
    points.remove(index);
    set_points(case_dir, &points)?;
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion_probes_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/controlDict"),
            "application simpleFoam;\nendTime 100;\nrunTimeModifiable false;\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn typed_points_are_read_or_refused_with_the_fix() {
        assert_eq!(parse_point("0.1 0 0.02").unwrap(), [0.1, 0.0, 0.02]);
        assert_eq!(parse_point("(1, 2, 3)").unwrap(), [1.0, 2.0, 3.0]);
        assert!(parse_point("1 2").unwrap_err().contains("x, y and z"));
        assert!(parse_point("1 two 3").unwrap_err().contains("not a number"));
        assert!(parse_point("1 2 NaN").is_err());
    }

    /// MON-06: adding a probe to a case with none writes the entry, and removing it again
    /// takes the entry out; runTimeModifiable is on once a probe changed.
    #[test]
    fn probes_are_added_and_removed_in_the_control_dict() {
        let dir = case("add");
        assert!(probe_points(&dir).is_empty());
        add_probe(&dir, "0.1 0 0.02").unwrap();
        let points = add_probe(&dir, "0.2, 0, 0.02").unwrap();
        assert_eq!(points, vec![[0.1, 0.0, 0.02], [0.2, 0.0, 0.02]]);
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(text.contains("runTimeModifiable true;"), "{text}");
        assert!(text.contains("type            probes;"), "{text}");
        assert!(add_probe(&dir, "0.1 0 0.02")
            .unwrap_err()
            .contains("already"));
        assert_eq!(remove_probe(&dir, 0).unwrap(), vec![[0.2, 0.0, 0.02]]);
        assert!(remove_probe(&dir, 5).is_err());
        remove_probe(&dir, 0).unwrap();
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(!text.contains("probes"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
