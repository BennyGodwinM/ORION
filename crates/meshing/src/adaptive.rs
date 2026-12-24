//! MSH-16: adaptive mesh refinement while the solver runs (`dynamicRefineFvMesh`).
//!
//! The user sets the field the mesh follows and the range of it that is refined, the refine
//! interval (steps), the most cells the mesh may have, the buffer layers (so that refined and
//! coarse cells never meet at more than 2:1), the most refinement levels, and whether the mesh
//! is unrefined again where the field is smooth. `dynamic_mesh_dict` writes them into
//! `constant/dynamicMeshDict`.
//!
//! The cell limit needs care. `dynamicRefineFvMesh` only stops refining once the mesh already
//! has `maxCells` cells, and a single refinement step may then split every cell into 8, so a
//! mesh just under `maxCells` can end a step with nearly 8 times as many (seen on real v2406:
//! `maxCells 3000` on a 100-cell mesh reached 6400 cells). ORION therefore writes `maxCells` as
//! one eighth of the limit the user sets, which keeps the mesh at or under the limit at every
//! step; the Mesh Workspace says so next to the field.
//!
//! MSH-15: refinement during a run with `dynamicRefineFvMesh` on a driver field the user picks.

use std::path::Path;

pub const HEADER: &str =
    "/*--------------------------------*- C++ -*----------------------------------*\\\n\
  | ORION: written by ORION; edit through the application.                      |\n\
  \\*---------------------------------------------------------------------------*/\n";

/// The most refinement levels the Mesh Workspace accepts.
pub const MAX_LEVELS: u32 = 6;

/// What a switched-off unrefine option writes: no point has a field value below it.
const NEVER: &str = "-1e30";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AdaptiveRefinement {
    /// The scalar field the mesh follows: an OpenFOAM word (`p`, `alpha.water`, `k`).
    pub field: String,
    /// Cells whose field value lies between `lower` and `upper` are refined.
    pub lower: f64,
    pub upper: f64,
    /// Refine every this many time steps (at least 1).
    pub refine_interval: u32,
    /// The most cells the mesh may have, at any step.
    pub max_cells: u64,
    /// Cells around a refined region that are refined too, so levels differ by at most 2:1.
    pub buffer_layers: u32,
    /// The most levels a cell is split (each level halves the cell size).
    pub max_levels: u32,
    /// `Some(level)`: cells where the field is below `level` are unrefined again. `None`: the
    /// mesh is never unrefined.
    pub unrefine_below: Option<f64>,
    /// The fluxes the solver keeps on faces, each with the velocity they are recalculated from
    /// after a change (`none`: carried over); `phi` for an incompressible solver.
    pub fluxes: Vec<(String, String)>,
}

impl Default for AdaptiveRefinement {
    fn default() -> Self {
        Self {
            field: "p".into(),
            lower: 0.0,
            upper: 1.0,
            refine_interval: 1,
            max_cells: 200_000,
            buffer_layers: 1,
            max_levels: 2,
            unrefine_below: None,
            fluxes: vec![("phi".into(), "none".into())],
        }
    }
}

fn is_word(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic())
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '.')
}

impl AdaptiveRefinement {
    /// The first problem with the settings, with the fix, or `Ok`.
    pub fn validate(&self) -> Result<(), String> {
        if !is_word(&self.field) {
            return Err(
                "The refinement field must start with a letter and use only letters, \
                 digits, dots and underscores, such as p or alpha.water."
                    .into(),
            );
        }
        if !(self.lower.is_finite() && self.upper.is_finite()) || self.lower >= self.upper {
            return Err(
                "The lower refine level must be a number below the upper one. Enter, \
                 for example, 0.001 and 0.999."
                    .into(),
            );
        }
        if self.refine_interval == 0 {
            return Err(
                "The refine interval must be at least 1 time step. Enter 1 to refine at \
                 every step."
                    .into(),
            );
        }
        if self.max_cells < 8 {
            return Err(
                "The maximum cell count must be at least 8. Enter the most cells the mesh \
                 may have, such as 200000."
                    .into(),
            );
        }
        if self.buffer_layers == 0 {
            return Err(
                "The buffer layers must be at least 1, so that refined and coarse \
                 cells differ by at most 2:1. Enter 1 or more."
                    .into(),
            );
        }
        if self.max_levels == 0 || self.max_levels > MAX_LEVELS {
            return Err(format!(
                "The most refinement levels must be from 1 to {MAX_LEVELS}. Enter a level in \
                 that range."
            ));
        }
        if let Some(level) = self.unrefine_below {
            if !level.is_finite() {
                return Err("The unrefine level must be a number, such as 0.001.".into());
            }
        }
        if let Some((name, vel)) = self.fluxes.iter().find(|(n, v)| !is_word(n) || !is_word(v)) {
            return Err(format!(
                "The flux pair ({name} {vel}) must be two names; use none for a flux that is \
                 not recalculated. Fix the names, such as phi and none."
            ));
        }
        Ok(())
    }

    /// The `maxCells` written to the dictionary: one eighth of the limit (see the module note),
    /// so that the mesh never has more than `max_cells` cells.
    pub fn written_max_cells(&self) -> u64 {
        (self.max_cells / 8).max(1)
    }

    /// `constant/dynamicMeshDict`.
    pub fn dynamic_mesh_dict(&self) -> String {
        let fluxes: String = self
            .fluxes
            .iter()
            .map(|(n, v)| format!("    ({n} {v})\n"))
            .collect();
        let unrefine = self
            .unrefine_below
            .map_or(NEVER.to_string(), |l| l.to_string());
        format!(
            "{HEADER}FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      dynamicMeshDict;\n}}\n\ndynamicFvMesh   dynamicRefineFvMesh;\n\nrefineInterval  {interval};\n\nfield           {field};\n\nlowerRefineLevel {lower};\nupperRefineLevel {upper};\n\nunrefineLevel   {unrefine};\n\nnBufferLayers   {buffer};\n\nmaxRefinement   {levels};\n\n// The limit is {limit} cells; OpenFOAM can split every cell in one step, so ORION\n// writes one eighth of it.\nmaxCells        {max};\n\ncorrectFluxes\n(\n{fluxes});\n\ndumpLevel       true;\n",
            interval = self.refine_interval,
            field = self.field,
            lower = self.lower,
            upper = self.upper,
            buffer = self.buffer_layers,
            levels = self.max_levels,
            limit = self.max_cells,
            max = self.written_max_cells(),
        )
    }

    /// Writes `constant/dynamicMeshDict` into `case_dir`.
    pub fn write_file(&self, case_dir: &Path) -> Result<(), String> {
        self.validate()?;
        let path = case_dir.join("constant/dynamicMeshDict");
        std::fs::create_dir_all(path.parent().unwrap_or(case_dir))
            .and_then(|()| std::fs::write(&path, self.dynamic_mesh_dict()))
            .map_err(|e| {
                format!(
                    "constant/dynamicMeshDict could not be written ({}). Check that the \
                     project folder is writable and try again.",
                    e.kind()
                )
            })
    }
}

/// One change of the cell count a solver log reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountChange {
    pub from: u64,
    pub to: u64,
    /// `true` for `Refined from A to B cells.`, `false` for `Unrefined from A to B cells.`
    pub refined: bool,
}

/// Every `Refined from A to B cells.` and `Unrefined from A to B cells.` line of `log`, in order.
pub fn parse_count_changes(log: &str) -> Vec<CountChange> {
    log.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (refined, rest) = match line.strip_prefix("Refined from ") {
                Some(r) => (true, r),
                None => (false, line.strip_prefix("Unrefined from ")?),
            };
            let (from, rest) = rest.split_once(" to ")?;
            let to = rest.strip_suffix(" cells.")?;
            Some(CountChange {
                from: from.trim().parse().ok()?,
                to: to.trim().parse().ok()?,
                refined,
            })
        })
        .collect()
}

/// MSH-16: the most cells the mesh had in a run that started with `start_cells`, and how many of
/// its changes left the mesh above `limit` cells.
pub fn peak_and_overshoots(start_cells: u64, log: &str, limit: u64) -> (u64, usize) {
    let changes = parse_count_changes(log);
    let peak = changes
        .iter()
        .map(|c| c.to)
        .max()
        .unwrap_or(start_cells)
        .max(start_cells);
    let over = changes.iter().filter(|c| c.to > limit).count();
    (peak, over)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_msh_16_the_dictionary_carries_every_control() {
        let a = AdaptiveRefinement {
            field: "alpha.water".into(),
            lower: 0.001,
            upper: 0.999,
            refine_interval: 5,
            max_cells: 200_000,
            buffer_layers: 2,
            max_levels: 3,
            unrefine_below: Some(10.0),
            fluxes: vec![
                ("phi".into(), "none".into()),
                ("rhoPhi".into(), "none".into()),
            ],
        };
        assert_eq!(a.validate(), Ok(()));
        let d = a.dynamic_mesh_dict();
        for want in [
            "dynamicFvMesh   dynamicRefineFvMesh;",
            "refineInterval  5;",
            "field           alpha.water;",
            "lowerRefineLevel 0.001;",
            "upperRefineLevel 0.999;",
            "unrefineLevel   10;",
            "nBufferLayers   2;",
            "maxRefinement   3;",
            "maxCells        25000;",
            "    (phi none)\n    (rhoPhi none)\n",
            "dumpLevel       true;",
        ] {
            assert!(d.contains(want), "{want}\n{d}");
        }
        // The unrefine option off writes a level no field value is below.
        let off = AdaptiveRefinement {
            unrefine_below: None,
            ..a
        };
        assert!(off.dynamic_mesh_dict().contains("unrefineLevel   -1e30;"));
    }

    #[test]
    fn test_msh_16_bad_settings_name_the_fix() {
        let ok = AdaptiveRefinement::default();
        let bad = |f: &dyn Fn(&mut AdaptiveRefinement), want: &str| {
            let mut a = ok.clone();
            f(&mut a);
            let e = a.validate().unwrap_err();
            assert!(e.contains(want), "{e}");
        };
        bad(&|a| a.field = "1p".into(), "refinement field");
        bad(&|a| a.lower = 2.0, "lower refine level");
        bad(&|a| a.refine_interval = 0, "refine interval");
        bad(&|a| a.max_cells = 0, "maximum cell count");
        bad(&|a| a.buffer_layers = 0, "buffer layers");
        bad(&|a| a.max_levels = 9, "from 1 to 6");
        bad(&|a| a.unrefine_below = Some(f64::NAN), "unrefine level");
        bad(
            &|a| a.fluxes = vec![("phi;".into(), "none".into())],
            "flux pair",
        );
    }

    #[test]
    fn test_msh_16_log_lines_give_the_cell_counts_and_overshoots() {
        let log = "Time = 1\nSelected 100 cells for refinement out of 100.\n\
                   Refined from 100 to 800 cells.\nTime = 9\nUnrefined from 800 to 300 cells.\n\
                   Refined from 300 to 2000 cells.\n";
        let changes = parse_count_changes(log);
        assert_eq!(changes.len(), 3);
        assert_eq!(
            changes[1],
            CountChange {
                from: 800,
                to: 300,
                refined: false
            }
        );
        assert_eq!(peak_and_overshoots(100, log, 1000), (2000, 1));
        assert_eq!(peak_and_overshoots(100, "", 1000), (100, 0));
    }
}
