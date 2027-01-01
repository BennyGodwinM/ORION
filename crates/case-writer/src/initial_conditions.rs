//! PHY-17: how the flow fields start. Uniform starts every cell at the inflow values the case
//! writes in `0/`. Mapping runs `mapFields <previous case> -consistent -sourceTime latestTime`
//! before the solver, which interpolates a previous solution of the same domain (a coarser mesh,
//! say) onto this case's mesh. Potential flow runs `potentialFoam -writep` on the case before the solver
//! (both OpenFOAM v2406 and OpenFOAM 11 have it), which replaces the uniform `0/U` and `0/p`
//! with a potential-flow solution, so the solver starts nearer its answer. Checked against both
//! real versions on pitzDaily with ORION's own fvSchemes/fvSolution: the first iteration's
//! initial residuals drop from 1 to 0.017 (Ux) and from 1 to 0.61 (p).

use serde::{Deserialize, Serialize};

/// The change-history field of the choice.
// not-ui-text-block: change-history field name
pub const INITIAL_CONDITIONS_FIELD: &str = "Initial conditions";

/// The change-history field of the previous case a mapped start maps from (its folder's name
/// only: a recorded value never holds a path).
// not-ui-text-block: change-history field name
pub const MAP_SOURCE_FIELD: &str = "Map initial fields from";

/// The potential-flow solve's non-orthogonal correctors (`fvSolution` `potentialFlow`).
pub const POTENTIAL_FLOW_CORRECTORS: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InitialCondition {
    /// The inflow values in every cell (what every case wrote before PHY-17).
    #[default]
    Uniform,
    /// `potentialFoam -writep` before the solver.
    PotentialFlow,
    /// `mapFields` from a previous solution (`WizardState::map_source`) before the solver.
    MapFromPrevious,
}

impl InitialCondition {
    pub const ALL: [InitialCondition; 3] = [
        InitialCondition::Uniform,
        InitialCondition::PotentialFlow,
        InitialCondition::MapFromPrevious,
    ];

    pub fn is_uniform(&self) -> bool {
        *self == InitialCondition::Uniform
    }

    /// The choice as Case Setup shows it.
    pub fn label(self) -> &'static str {
        match self {
            InitialCondition::Uniform => {
                ui_text::tr!("case_writer.initial_conditions.uniform_the_inflow_values_everywhere")
            }
            InitialCondition::PotentialFlow => ui_text::tr!(
                "case_writer.initial_conditions.potential_flow_potentialfoam_before_the"
            ),
            InitialCondition::MapFromPrevious => ui_text::tr!(
                "case_writer.initial_conditions.map_from_a_previous_solution_mapfields"
            ),
        }
    }

    /// The change-history value.
    // not-ui-text-block: saved change-history value
    pub fn history_value(self) -> &'static str {
        match self {
            InitialCondition::Uniform => "Uniform",
            InitialCondition::PotentialFlow => "Potential flow",
            InitialCondition::MapFromPrevious => "Mapped from a previous solution",
        }
    }

    pub fn from_history_value(value: &str) -> Option<InitialCondition> {
        Self::ALL.into_iter().find(|c| c.history_value() == value)
    }

    /// The program and its arguments to run on the case before the solver, if any: the case
    /// folder and (mapping) the previous case's folder as the solver sees them.
    pub fn pre_solve_command(
        self,
        case_dir_arg: &str,
        source_arg: Option<&str>,
    ) -> Option<(&'static str, Vec<String>)> {
        match self {
            InitialCondition::Uniform => None,
            InitialCondition::PotentialFlow => Some((
                "potentialFoam",
                vec![
                    "-writep".to_string(),
                    "-case".to_string(),
                    case_dir_arg.to_string(),
                ],
            )),
            InitialCondition::MapFromPrevious => Some((
                "mapFields",
                vec![
                    source_arg?.to_string(),
                    "-consistent".to_string(),
                    "-sourceTime".to_string(),
                    "latestTime".to_string(),
                    "-case".to_string(),
                    case_dir_arg.to_string(),
                ],
            )),
        }
    }

    /// The stage text while it runs.
    pub fn stage_text(self) -> &'static str {
        match self {
            InitialCondition::MapFromPrevious => {
                ui_text::tr!("case_writer.initial_conditions.mapping_the_fields_from_the_previous")
            }
            _ => ui_text::tr!(
                "case_writer.initial_conditions.initialising_the_fields_potential_flow"
            ),
        }
    }
}

/// The marker line `fvSolution` carries for a potential-flow start; the run reads it.
pub const POTENTIAL_FLOW_MARKER: &str = "// ORION: initial conditions: potential flow";
/// The start of the marker line `fvSolution` carries for a mapped start, followed by the
/// previous case's folder; the run reads it.
pub const MAP_MARKER_PREFIX: &str = "// ORION: initial conditions: map from ";

/// The marker lines (each ending in a newline) for `initial` (mapping from `source`).
pub fn marker(initial: InitialCondition, source: Option<&std::path::Path>) -> String {
    match (initial, source) {
        (InitialCondition::PotentialFlow, _) => format!("{POTENTIAL_FLOW_MARKER}\n"),
        (InitialCondition::MapFromPrevious, Some(source)) => {
            // path-ok: the run reads the previous case's folder back from this marker
            format!("{MAP_MARKER_PREFIX}{}\n", source.to_string_lossy())
        }
        _ => String::new(),
    }
}

/// How the case written in `case_dir` starts, from its `system/fvSolution` markers: potential
/// flow, mapping (with the previous case's folder), or uniform (no marker, no file).
pub fn from_case(case_dir: &std::path::Path) -> (InitialCondition, Option<std::path::PathBuf>) {
    let text = std::fs::read_to_string(case_dir.join("system/fvSolution")).unwrap_or_default();
    for line in text.lines() {
        let line = line.trim();
        if line == POTENTIAL_FLOW_MARKER {
            return (InitialCondition::PotentialFlow, None);
        }
        if let Some(source) = line.strip_prefix(MAP_MARKER_PREFIX) {
            return (
                InitialCondition::MapFromPrevious,
                Some(std::path::PathBuf::from(source.trim())),
            );
        }
    }
    (InitialCondition::Uniform, None)
}

/// The `fvSolution` entries `potentialFoam` reads: the `Phi` solver (inside `solvers`).
pub const PHI_SOLVER: &str = "    Phi\n    {\n        solver GAMG;\n        smoother GaussSeidel;\n        tolerance 1e-06;\n        relTol 0.01;\n    }\n";

/// The `fvSchemes` divergence scheme `potentialFoam -writep` reads for the pressure.
pub const WRITEP_DIV_SCHEME: &str = "    div(div(phi,U)) Gauss linear;\n";

/// The `fvSolution` `potentialFlow` dictionary.
pub fn potential_flow_dict() -> String {
    format!("potentialFlow\n{{\n    nNonOrthogonalCorrectors {POTENTIAL_FLOW_CORRECTORS};\n}}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_phy_17_choices_and_commands() {
        assert_eq!(InitialCondition::default(), InitialCondition::Uniform);
        assert_eq!(
            InitialCondition::Uniform.pre_solve_command("/c", None),
            None
        );
        assert_eq!(
            InitialCondition::MapFromPrevious.pre_solve_command("/c", None),
            None,
            "no previous case: nothing to map"
        );
        assert_eq!(
            InitialCondition::MapFromPrevious
                .pre_solve_command("/mnt/c/fine", Some("/mnt/c/coarse"))
                .unwrap()
                .1,
            [
                "/mnt/c/coarse",
                "-consistent",
                "-sourceTime",
                "latestTime",
                "-case",
                "/mnt/c/fine"
            ]
        );
        assert_eq!(
            InitialCondition::PotentialFlow.pre_solve_command("/mnt/c/case", None),
            Some((
                "potentialFoam",
                vec!["-writep".into(), "-case".into(), "/mnt/c/case".into()]
            ))
        );
        for c in InitialCondition::ALL {
            assert_eq!(
                InitialCondition::from_history_value(c.history_value()),
                Some(c)
            );
        }
        assert_eq!(InitialCondition::from_history_value("Mapped"), None);
    }

    /// PHY-17: the run reads the start back from the markers `fvSolution` carries.
    #[test]
    fn test_phy_17_markers_round_trip() {
        let dir = std::env::temp_dir().join(format!("orion-phy17-marker-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("system")).unwrap();
        assert_eq!(from_case(&dir), (InitialCondition::Uniform, None));
        let source = std::path::Path::new(r"C:\cases\coarse wing");
        for (initial, src) in [
            (InitialCondition::Uniform, None),
            (InitialCondition::PotentialFlow, None),
            (
                InitialCondition::MapFromPrevious,
                Some(source.to_path_buf()),
            ),
        ] {
            let text = format!("solvers {{}}\n{}", marker(initial, src.as_deref()));
            std::fs::write(dir.join("system/fvSolution"), text).unwrap();
            assert_eq!(from_case(&dir), (initial, src));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
