//! MSH-08: the preview of the base grid before the full volume mesh is built.
//!
//! The base grid is known from the domain box and the base cell size alone, so the preview does
//! not mesh anything: it gives the cell counts and sizes the background mesh will have
//! (`case_writer::background_cells`), says how far the achieved cell size is from the setting,
//! and draws the grid as lines on the three faces of the domain that meet at its lowest corner.
//! The surface mesh the preview shows is the geometry itself, at the cell size each surface
//! level gives (`surface_cell_size`: base ÷ 2^level).
//!
//! The work is proportional to the number of lines drawn (at most `MAX_LINES_PER_AXIS` per
//! direction on each face), never to the number of cells, so a base grid of 10 million cells
//! previews in milliseconds (MSH-08: under 5 s).

use crate::case_writer::background_cells;
use crate::zone_outline::Polyline;

/// MSH-08: how far the achieved cell size may be from the setting for the preview to call it a
/// match, in percent.
pub const MATCH_PERCENT: f64 = 1.0;

/// The most grid lines drawn along one direction of one face; a finer grid draws every k-th line.
pub const MAX_LINES_PER_AXIS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaseGrid {
    /// The cell count along X, Y and Z.
    pub counts: [u32; 3],
    /// The achieved cell size along each axis (domain length ÷ count).
    pub cell_size: [f64; 3],
    /// The base cell size the user set.
    pub setting: f64,
}

impl BaseGrid {
    /// The number of cells of the background mesh.
    pub fn cells(&self) -> u64 {
        self.counts.iter().map(|c| u64::from(*c)).product()
    }

    /// How far below the setting the achieved size is on the worst axis, in percent. The grid
    /// never has a cell longer than the setting, so this is never negative.
    pub fn worst_deviation_percent(&self) -> f64 {
        self.cell_size
            .iter()
            .map(|s| (self.setting - s) / self.setting * 100.0)
            .fold(0.0, f64::max)
    }

    /// MSH-08: the preview cell size is within [`MATCH_PERCENT`] of the setting on every axis.
    pub fn matches_setting(&self) -> bool {
        self.worst_deviation_percent() <= MATCH_PERCENT
    }

    /// A base cell size, rounded up to 4 significant digits, that fits the worst axis exactly,
    /// or `None` when the grid already matches the setting. The other axes can still differ.
    pub fn suggested_setting(&self, min: [f64; 3], max: [f64; 3]) -> Option<f64> {
        if self.matches_setting() {
            return None;
        }
        let worst = (0..3).max_by(|a, b| {
            let dev = |i: usize| self.setting - self.cell_size[i];
            dev(*a).total_cmp(&dev(*b))
        })?;
        let exact = (max[worst] - min[worst]) / f64::from(self.counts[worst]);
        let digits = 3 - exact.abs().log10().floor() as i32;
        let scale = 10f64.powi(digits);
        Some((exact * scale).ceil() / scale)
    }

    /// The text the Mesh Workspace shows under the base cell size.
    pub fn text(&self, unit: &str, min: [f64; 3], max: [f64; 3]) -> String {
        let [nx, ny, nz] = self.counts;
        let mut text = ui_text::tr!(
            "meshing.preview.base_grid_x_x_cells_x",
            nx = nx,
            ny = ny,
            nz = nz,
            cells = self.cells(),
            cell_size = format!("{:.4}", self.cell_size[0]),
            cell_size2 = format!("{:.4}", self.cell_size[1]),
            cell_size3 = format!("{:.4}", self.cell_size[2]),
            unit = unit
        );
        if self.matches_setting() {
            text.push_str(&ui_text::tr!(
                "meshing.preview.the_cell_size_is_within_of",
                MATCH_PERCENT = MATCH_PERCENT
            ));
        } else {
            let dev = self.worst_deviation_percent();
            text.push_str(&ui_text::tr!(
                "meshing.preview.the_cell_size_is_below_the",
                dev = format!("{:.1}", dev)
            ));
            if let Some(s) = self.suggested_setting(min, max) {
                text.push_str(&ui_text::tr!(
                    "meshing.preview.enter_to_fit_the_longest_gap",
                    s = s,
                    unit = unit
                ));
            }
        }
        text
    }
}

/// The base grid of the domain `min`..`max` for the base cell size `base`; the error names the
/// fix (`background_cells`).
pub fn base_grid(min: [f64; 3], max: [f64; 3], base: f64) -> Result<BaseGrid, String> {
    let (counts, cell_size) = background_cells(min, max, base)?;
    Ok(BaseGrid {
        counts,
        cell_size,
        setting: base,
    })
}

/// The cell size at surface refinement `level`: the base size halved `level` times.
pub fn surface_cell_size(base: f64, level: u32) -> f64 {
    base / f64::from(1u32 << level.min(30))
}

/// The grid drawn on the three faces of the domain at its lowest corner (x = min, y = min and
/// z = min), as two-point polylines, plus the domain's outer box is left to the caller. A grid
/// finer than [`MAX_LINES_PER_AXIS`] draws every k-th line (and always the last).
pub fn grid_outline(min: [f64; 3], max: [f64; 3], grid: &BaseGrid) -> Vec<Polyline> {
    let positions = |axis: usize| -> Vec<f64> {
        let n = grid.counts[axis];
        let stride = n.div_ceil(MAX_LINES_PER_AXIS).max(1);
        let mut at: Vec<u32> = (0..=n).step_by(stride as usize).collect();
        if at.last() != Some(&n) {
            at.push(n);
        }
        at.into_iter()
            .map(|i| min[axis] + f64::from(i) * grid.cell_size[axis])
            .collect()
    };
    let mut lines = Vec::new();
    for normal in 0..3 {
        let (b, c) = match normal {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let point = |vb: f64, vc: f64| {
            let mut p = [0.0; 3];
            p[normal] = min[normal];
            p[b] = vb;
            p[c] = vc;
            p
        };
        for vb in positions(b) {
            lines.push(vec![point(vb, min[c]), point(vb, max[c])]);
        }
        for vc in positions(c) {
            lines.push(vec![point(min[b], vc), point(max[b], vc)]);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ten_million_cell_base_grid_previews_within_one_percent_in_well_under_5_s() {
        // 215^3 = 9,938,375 cells of 0.01 each (the domain is 215 cells less 0.1 % long).
        let side = 215.0 * 0.01 * 0.999;
        let start = std::time::Instant::now();
        let grid = base_grid([0.0; 3], [side; 3], 0.01).unwrap();
        let lines = grid_outline([0.0; 3], [side; 3], &grid);
        let elapsed = start.elapsed();
        assert_eq!(grid.counts, [215, 215, 215]);
        assert_eq!(grid.cells(), 9_938_375);
        assert!(grid.cells() >= 9_900_000);
        assert!(elapsed.as_secs_f64() < 5.0, "{elapsed:?}");
        assert!(grid.matches_setting(), "{}", grid.worst_deviation_percent());
        for s in grid.cell_size {
            assert!((s / 0.01 - 1.0).abs() <= 0.01);
        }
        // Three faces, two directions, every 3rd line of 215 (and the last).
        assert!(lines.len() <= 3 * 2 * (MAX_LINES_PER_AXIS as usize + 2));
        assert!(lines.iter().all(|l| l.len() == 2));
    }

    #[test]
    fn a_coarse_grid_that_misses_the_setting_says_so_and_suggests_a_size() {
        // 2.5 long with cells of 1: 3 cells of 0.8333.
        let grid = base_grid([0.0; 3], [2.5, 3.0, 3.0], 1.0).unwrap();
        assert_eq!(grid.counts, [3, 3, 3]);
        assert!(!grid.matches_setting());
        assert!((grid.worst_deviation_percent() - 16.666).abs() < 0.01);
        let suggested = grid.suggested_setting([0.0; 3], [2.5, 3.0, 3.0]).unwrap();
        assert!((suggested - 0.8334).abs() < 1e-9, "{suggested}");
        let text = grid.text("m", [0.0; 3], [2.5, 3.0, 3.0]);
        assert!(text.contains("3 x 3 x 3 = 27 cells"), "{text}");
        assert!(text.contains("16.7 % below the setting"), "{text}");
        assert!(text.contains("Enter 0.8334 m"), "{text}");
        // The suggested size then fits the first axis.
        let fitted = base_grid([0.0; 3], [2.5, 3.0, 3.0], suggested).unwrap();
        assert_eq!(fitted.counts[0], 3);
        assert!(fitted.worst_deviation_percent() < 20.0);
    }

    #[test]
    fn an_exact_grid_matches_and_the_outline_lies_on_the_domain_faces() {
        let (min, max) = ([-1.0, -2.0, 0.0], [3.0, 2.0, 2.0]);
        let grid = base_grid(min, max, 0.5).unwrap();
        assert_eq!(grid.counts, [8, 8, 4]);
        assert_eq!(grid.worst_deviation_percent(), 0.0);
        assert_eq!(grid.suggested_setting(min, max), None);
        let lines = grid_outline(min, max, &grid);
        // Per face: (n_b + 1) + (n_c + 1) lines: (9+5) + (9+5) + (9+9).
        assert_eq!(lines.len(), 14 + 14 + 18);
        for l in &lines {
            for p in l {
                for a in 0..3 {
                    assert!(p[a] >= min[a] - 1e-12 && p[a] <= max[a] + 1e-12, "{p:?}");
                }
                // On one of the three low faces.
                assert!((0..3).any(|a| p[a] == min[a]), "{p:?}");
            }
        }
    }

    #[test]
    fn surface_cell_size_halves_per_level() {
        assert_eq!(surface_cell_size(0.64, 0), 0.64);
        assert_eq!(surface_cell_size(0.64, 3), 0.08);
    }

    #[test]
    fn an_unusable_base_size_is_refused_with_the_fix() {
        assert!(base_grid([0.0; 3], [1.0; 3], 0.0)
            .unwrap_err()
            .contains("Enter a positive size"));
    }
}
