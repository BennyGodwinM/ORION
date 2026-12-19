//! MSH-12 (epic hjPfSiw, issue #76): distance-based refinement shells. Each shell grows outward
//! from the geometry surface at a ratio the user sets, so cell size grades from fine at the body
//! to coarse far away without hand-writing snappyHexMesh dictionaries.
//!
//! Shell `k` (1-based) reaches `inner_distance · growth_ratio^(k−1)` from the surface at level
//! `Max level − k`, where "Max level" is the surface-wide one (the lowest Max level of any surface
//! region, the same value the snappyHexMeshDict writes as the geometry's `level`). Shells are
//! per surface (the geometry as a whole), never per patch, and are off by default: `None` in
//! `MeshSettings::shells` is "Refinement shells: off", and a project saved before this epic loads
//! with none.
//!
//! The shells are merged with the automatic near-surface refinement
//! (`case_writer::near_surface_refinement`) into the one `refinementRegions … mode distance`
//! entry snappyHexMesh allows per geometry: at every distance the written level is the higher of
//! the two (`merged_levels`). Lengths are in the project's length unit, as every `MeshSettings`
//! length is.

use crate::case_writer::MeshSettings;

/// The most shells a surface may have. Each shell is a level coarser than the one inside it, so
/// more than this would reach below level 0 for any practical Max level (`MAX_SURFACE_LEVEL` is
/// 10) and the cell count grows with every shell.
pub const MAX_SHELLS: u32 = 5;

/// `maxGlobalCells` in the written `snappyHexMeshDict`: the cell count above which
/// snappyHexMesh itself stops refining. The shells' cell-count estimate is checked against it
/// before any process starts (TOR-02-EOJS2ka).
pub const MAX_GLOBAL_CELLS: u64 = 50_000_000;

/// The user's shell values. Present in `MeshSettings::shells` only while shells are on.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShellSettings {
    /// Distance of the first (innermost) shell from the surface, in the project's length unit.
    pub inner_distance: f64,
    /// Each shell reaches this many times the distance of the one inside it. Above 1.
    pub growth_ratio: f64,
    /// How many shells, 1 to `MAX_SHELLS`.
    pub count: u32,
}

/// Which shell field a problem belongs to (the field the message is shown next to).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShellField {
    InnerDistance,
    GrowthRatio,
    Count,
}

/// A problem with the shell settings: the field it belongs to and the message (naming the problem
/// and the fix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellProblem {
    pub field: ShellField,
    pub message: String,
}

impl ShellProblem {
    fn new(field: ShellField, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

const INNER_EMPTY: &str = "Shell inner distance is empty. Enter a distance greater than 0.";
const INNER_RANGE: &str = "Shell inner distance must be greater than 0. Enter a positive distance.";
const RATIO_EMPTY: &str = "Growth ratio is empty. Enter a ratio above 1.";
const RATIO_RANGE: &str = "Growth ratio must be greater than 1. Enter a ratio above 1.";
const COUNT_EMPTY: &str = "Shell count is empty. Enter a count from 1 to 5.";
const COUNT_RANGE: &str = "Shell count must be from 1 to 5. Enter a count from 1 to 5.";

/// TOR-02-K2a4FJF: the shell count that needs a higher Max level than the surface has.
pub fn level_problem(count: u32, patch: &str, max_level: u32) -> String {
    if max_level == 0 {
        format!(
            "Shell count {count} needs '{patch}' at a Max level of at least {count}, because \
             each shell is one level lower. Raise the Max level for '{patch}'."
        )
    } else {
        format!(
            "Shell count {count} needs '{patch}' at a Max level of at least {count}, because \
             each shell is one level lower. Lower the shell count to {max_level} or raise the \
             Max level for '{patch}'."
        )
    }
}

impl ShellSettings {
    /// TOR-02-K2a4FJF: the three field texts as settings, or the first problem (inner distance,
    /// then ratio, then count) with the field it belongs to. `surface` is the patch whose Max
    /// level limits the count (the surface-wide minimum of the Max levels) and that level; `None`
    /// skips only the level check.
    pub fn parse(
        inner: &str,
        ratio: &str,
        count: &str,
        surface: Option<(&str, u32)>,
    ) -> Result<Self, ShellProblem> {
        let number = |text: &str, field, empty: &str, range: &str| -> Result<f64, ShellProblem> {
            let text = text.trim();
            if text.is_empty() {
                return Err(ShellProblem::new(field, empty));
            }
            text.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| ShellProblem::new(field, range))
        };
        let inner_distance = number(inner, ShellField::InnerDistance, INNER_EMPTY, INNER_RANGE)?;
        if inner_distance <= 0.0 {
            return Err(ShellProblem::new(ShellField::InnerDistance, INNER_RANGE));
        }
        let growth_ratio = number(ratio, ShellField::GrowthRatio, RATIO_EMPTY, RATIO_RANGE)?;
        if growth_ratio <= 1.0 {
            return Err(ShellProblem::new(ShellField::GrowthRatio, RATIO_RANGE));
        }
        let count_text = count.trim();
        if count_text.is_empty() {
            return Err(ShellProblem::new(ShellField::Count, COUNT_EMPTY));
        }
        let count = count_text
            .parse::<u32>()
            .ok()
            .filter(|c| (1..=MAX_SHELLS).contains(c))
            .ok_or_else(|| ShellProblem::new(ShellField::Count, COUNT_RANGE))?;
        let settings = Self {
            inner_distance,
            growth_ratio,
            count,
        };
        if let Some((patch, max_level)) = surface {
            settings.check_level(patch, max_level)?;
        }
        Ok(settings)
    }

    /// The values themselves valid (a project file can hold anything): finite, positive
    /// distance, ratio above 1, count 1 to `MAX_SHELLS`. The first problem names its field.
    pub fn validate(&self) -> Result<(), ShellProblem> {
        if !(self.inner_distance.is_finite() && self.inner_distance > 0.0) {
            return Err(ShellProblem::new(ShellField::InnerDistance, INNER_RANGE));
        }
        if !(self.growth_ratio.is_finite() && self.growth_ratio > 1.0) {
            return Err(ShellProblem::new(ShellField::GrowthRatio, RATIO_RANGE));
        }
        if !(1..=MAX_SHELLS).contains(&self.count) {
            return Err(ShellProblem::new(ShellField::Count, COUNT_RANGE));
        }
        Ok(())
    }

    /// TOR-02-K2a4FJF: every shell needs a level of at least 0, so the count may not exceed the
    /// surface's Max level.
    pub fn check_level(&self, patch: &str, max_level: u32) -> Result<(), ShellProblem> {
        if self.count > max_level {
            return Err(ShellProblem::new(
                ShellField::Count,
                level_problem(self.count, patch, max_level),
            ));
        }
        Ok(())
    }

    /// Each shell as (distance from the surface, level), innermost first. Shell `k` is at
    /// `inner_distance · growth_ratio^(k−1)` and level `max_level − k`. Callers check
    /// `check_level` first; a shell that would be below level 0 is not produced.
    pub fn levels(&self, max_level: u32) -> Vec<(f64, u32)> {
        (1..=self.count)
            .filter(|k| *k <= max_level)
            .map(|k| {
                (
                    self.inner_distance * self.growth_ratio.powi(k as i32 - 1),
                    max_level - k,
                )
            })
            .collect()
    }
}

/// The patch as the user reads it (the unnamed-faces region has no name of its own).
fn patch_display(patch: &str) -> &str {
    if patch == crate::case_writer::UNNAMED_REGION {
        "(unnamed faces)"
    } else {
        patch
    }
}

/// The surface-wide Max level and the patch that sets it: the lowest Max level of any surface
/// region (what `write_case` writes as the geometry's `level`), and the first region having it.
/// `None` when the settings hold no surface levels.
pub fn surface_max_level(settings: &MeshSettings) -> Option<(&str, u32)> {
    surface_max_level_of(&settings.surface_levels)
}

/// `surface_max_level` for a list of surface levels.
pub fn surface_max_level_of(levels: &[crate::case_writer::PatchLevels]) -> Option<(&str, u32)> {
    levels
        .iter()
        .min_by_key(|l| l.max)
        .map(|l| (patch_display(&l.patch), l.max))
}

/// The level a (distance, level) list asks for at `distance`: that of the first entry reaching
/// at least that far, or 0 beyond the last (snappyHexMesh refines no further).
fn level_at(levels: &[(f64, u32)], distance: f64) -> u32 {
    levels
        .iter()
        .find(|(d, _)| *d >= distance)
        .map_or(0, |(_, level)| *level)
}

/// TOR-02-UBV5rQX: the one distance entry written for the geometry. At every distance the level
/// is the higher of what the automatic near-surface refinement (`automatic`) and the shells
/// (`shells`) ask for there. Both lists are (distance, level), ascending in distance with
/// non-increasing levels. Entries that repeat the level of the one before are dropped (the same
/// level out to the farther distance is written once, at that distance), so the list is strictly
/// increasing in distance and strictly decreasing in level.
pub fn merged_levels(automatic: &[(f64, u32)], shells: &[(f64, u32)]) -> Vec<(f64, u32)> {
    let mut distances: Vec<f64> = automatic.iter().chain(shells).map(|(d, _)| *d).collect();
    distances.sort_by(f64::total_cmp);
    distances.dedup();
    let mut merged: Vec<(f64, u32)> = Vec::new();
    for d in distances {
        let level = level_at(automatic, d).max(level_at(shells, d));
        match merged.last_mut() {
            // The same level reaches farther: extend the entry instead of repeating it.
            Some((last_d, last_level)) if *last_level == level => *last_d = d,
            _ => merged.push((d, level)),
        }
    }
    merged
}

/// The merged distance levels `write_case` writes for `settings`: the automatic near-surface
/// refinement alone when shells are off, otherwise merged with the shells.
pub fn distance_levels(settings: &MeshSettings) -> Vec<(f64, u32)> {
    let automatic = crate::case_writer::near_surface_refinement(settings);
    match (settings.shells, surface_max_level(settings)) {
        (Some(shells), Some((_, max_level))) => {
            merged_levels(&automatic, &shells.levels(max_level))
        }
        _ => automatic,
    }
}

/// TOR-02-EOJS2ka: an upper-bound estimate of the cells the mesh would have, from the geometry's
/// bounding box (`body_min`..`body_max`), the domain box, the base cell size and the distance
/// levels. The background is the domain volume over the base cell volume; each distance band (out
/// to the next entry's distance) adds the volume of the body's bounding box grown by that
/// distance, clipped to the domain and less what the nearer bands hold, over the volume of a cell
/// of that band's level (`base / 2^level` on a side). All values are in the same length unit.
///
/// The bounding box overstates a thin body's near bands, so the estimate errs high. It is the
/// number meshing is refused on, and the number the message names.
pub fn estimate_cells(
    body_min: [f64; 3],
    body_max: [f64; 3],
    domain_min: [f64; 3],
    domain_max: [f64; 3],
    base: f64,
    levels: &[(f64, u32)],
) -> f64 {
    let volume_within = |distance: f64| -> f64 {
        (0..3)
            .map(|a| {
                let lo = (body_min[a] - distance).max(domain_min[a]);
                let hi = (body_max[a] + distance).min(domain_max[a]);
                (hi - lo).max(0.0)
            })
            .product()
    };
    let cell_volume = |level: u32| (base / f64::from(1u32 << level)).powi(3);
    let domain_volume: f64 = (0..3).map(|a| domain_max[a] - domain_min[a]).product();
    let mut cells = domain_volume / base.powi(3);
    let mut inner = volume_within(0.0);
    // MSH-18 (found by `real_msh18_estimate` on a NACA 0012 wing, 43 % under the real count):
    // snappyHexMesh keeps `N_CELLS_BETWEEN_LEVELS` cells of each level between that level and the
    // next coarser one, so a level's region reaches at least that many of its own cells, plus the
    // same for every finer level inside it, from the surface — further than the distance asked
    // for, which for the automatic bands is only two cells. Each band's outer distance is the
    // larger of the two (and never nearer than the band inside it).
    let deepest = levels.iter().map(|(_, l)| *l).max().unwrap_or(0);
    let buffer = |level: u32| {
        f64::from(crate::case_writer::N_CELLS_BETWEEN_LEVELS)
            * (level..=deepest)
                .map(|j| base / f64::from(1u32 << j))
                .sum::<f64>()
    };
    let mut reach = 0.0f64;
    for (distance, level) in levels {
        reach = reach.max(distance.max(buffer(*level)));
        let outer = volume_within(reach);
        cells += (outer - inner).max(0.0) / cell_volume(*level);
        inner = outer;
    }
    cells
}

/// TOR-02-EOJS2ka: the refusal text for an estimate above `MAX_GLOBAL_CELLS`, or `None` when the
/// estimate is within it. Names the estimate, the limit and the fix.
pub fn cell_limit_problem(estimate: f64) -> Option<String> {
    (estimate > MAX_GLOBAL_CELLS as f64).then(|| {
        format!(
            "Cannot mesh: the refinement shells would make about {} cells, above this case's \
             limit of {MAX_GLOBAL_CELLS} cells. Use fewer or thinner shells, or a coarser base \
             cell size.",
            estimate.round() as u64
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_writer::PatchLevels;

    fn wing_settings(min: u32, max: u32, shells: Option<ShellSettings>) -> MeshSettings {
        MeshSettings {
            base_cell_size: Some(0.25),
            surface_levels: vec![PatchLevels {
                patch: "wing".into(),
                min,
                max,
                derived: false,
            }],
            shells,
            ..MeshSettings::default()
        }
    }

    fn shells_100_5_3() -> ShellSettings {
        ShellSettings {
            inner_distance: 0.1,
            growth_ratio: 5.0,
            count: 3,
        }
    }

    /// TOR-02-YpaSDLh: shell k is at d0·r^(k−1) and level Max level − k.
    #[test]
    fn test_tor_02_ypasdlh_shell_distances_and_levels() {
        let levels = shells_100_5_3().levels(5);
        assert_eq!(levels.len(), 3);
        for ((d, l), (ed, el)) in levels.iter().zip([(0.1, 4), (0.5, 3), (2.5, 2)]) {
            assert!((d - ed).abs() < 1e-12 && *l == el, "{levels:?}");
        }
    }

    /// TOR-02-K2a4FJF: each message, the field it belongs to, in order.
    #[test]
    fn test_tor_02_k2a4fjf_validation_messages() {
        let wing = Some(("wing", 4u32));
        let p = |i, r, c| ShellSettings::parse(i, r, c, wing).unwrap_err();
        let e = p("", "", "");
        assert_eq!(e.field, ShellField::InnerDistance);
        assert_eq!(
            e.message,
            "Shell inner distance is empty. Enter a distance greater than 0."
        );
        let e = p("0", "", "");
        assert_eq!(
            e.message,
            "Shell inner distance must be greater than 0. Enter a positive distance."
        );
        let e = p("100", "1", "");
        assert_eq!(e.field, ShellField::GrowthRatio);
        assert_eq!(
            e.message,
            "Growth ratio must be greater than 1. Enter a ratio above 1."
        );
        let e = p("100", "5", "6");
        assert_eq!(e.field, ShellField::Count);
        assert_eq!(
            e.message,
            "Shell count must be from 1 to 5. Enter a count from 1 to 5."
        );
        let e = p("100", "5", "5");
        assert_eq!(
            e.message,
            "Shell count 5 needs 'wing' at a Max level of at least 5, because each shell is one \
             level lower. Lower the shell count to 4 or raise the Max level for 'wing'."
        );
        assert!(ShellSettings::parse("100", "5", "4", wing).is_ok());
        assert!(p("abc", "5", "3")
            .message
            .contains("must be greater than 0"));
        assert!(p("100", "NaN", "3").message.contains("greater than 1"));
    }

    /// TOR-02-UBV5rQX: the wing box merge — exactly the shell pairs, and at every distance the
    /// higher of the two levels.
    #[test]
    fn test_tor_02_ubv5rqx_merge_is_the_higher_level_everywhere() {
        let settings = wing_settings(5, 5, Some(shells_100_5_3()));
        let automatic = crate::case_writer::near_surface_refinement(&settings);
        let shells = shells_100_5_3().levels(5);
        let merged = distance_levels(&settings);
        for (d, l) in [(0.1, 4), (0.5, 3), (2.5, 2)] {
            assert!(
                merged
                    .iter()
                    .any(|(md, ml)| (md - d).abs() < 1e-12 && *ml == l),
                "{merged:?}"
            );
        }
        // Strictly increasing distance, strictly decreasing level.
        assert!(merged
            .windows(2)
            .all(|w| w[0].0 < w[1].0 && w[0].1 > w[1].1));
        // The higher level at every distance, sampled densely.
        for i in 1..3000 {
            let d = f64::from(i) * 0.001;
            let want = level_at(&automatic, d).max(level_at(&shells, d));
            assert_eq!(level_at(&merged, d), want, "at {d} m: {merged:?}");
        }
    }

    /// With shells off the written list is the automatic block unchanged.
    #[test]
    fn test_off_leaves_the_automatic_block_unchanged() {
        let settings = wing_settings(5, 5, None);
        assert_eq!(
            distance_levels(&settings),
            crate::case_writer::near_surface_refinement(&settings)
        );
    }

    /// TOR-02-EOJS2ka: the wing box with shells of 3000 mm, ratio 2, count 5 is above the limit,
    /// the standard 100 mm / 5 / 3 case is far under it, and the message names all three parts.
    #[test]
    fn test_tor_02_eojs2ka_estimate_against_the_limit() {
        let body_min = [0.0, 0.0, 0.0];
        let body_max = [1.0, 0.1, 0.2];
        let domain_min = [-10.0, -10.0, -10.0];
        let domain_max = [21.0, 10.1, 10.2];
        let big = wing_settings(
            5,
            5,
            Some(ShellSettings {
                inner_distance: 3.0,
                growth_ratio: 2.0,
                count: 5,
            }),
        );
        let est = estimate_cells(
            body_min,
            body_max,
            domain_min,
            domain_max,
            0.25,
            &distance_levels(&big),
        );
        let message = cell_limit_problem(est).expect("above the limit");
        assert!(est > MAX_GLOBAL_CELLS as f64, "{est}");
        assert!(message.starts_with("Cannot mesh: the refinement shells would make about "));
        assert!(message.contains("above this case's limit of 50000000 cells."));
        assert!(message.ends_with("Use fewer or thinner shells, or a coarser base cell size."));

        let standard = wing_settings(5, 5, Some(shells_100_5_3()));
        let est = estimate_cells(
            body_min,
            body_max,
            domain_min,
            domain_max,
            0.25,
            &distance_levels(&standard),
        );
        assert!(est < 5.0e6 && cell_limit_problem(est).is_none(), "{est}");
    }
}
