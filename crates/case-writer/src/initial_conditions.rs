//! PHY-17: how the flow fields start. Uniform starts every cell at the inflow values the case
//! writes in `0/`. Potential flow runs `potentialFoam -writep` on the case before the solver
//! (both OpenFOAM v2406 and OpenFOAM 11 have it), which replaces the uniform `0/U` and `0/p`
//! with a potential-flow solution, so the solver starts nearer its answer. Checked against both
//! real versions on pitzDaily with ORION's own fvSchemes/fvSolution: the first iteration's
//! initial residuals drop from 1 to 0.017 (Ux) and from 1 to 0.61 (p).

use serde::{Deserialize, Serialize};

/// The change-history field of the choice.
pub const INITIAL_CONDITIONS_FIELD: &str = "Initial conditions";

/// The potential-flow solve's non-orthogonal correctors (`fvSolution` `potentialFlow`).
pub const POTENTIAL_FLOW_CORRECTORS: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InitialCondition {
    /// The inflow values in every cell (what every case wrote before PHY-17).
    #[default]
    Uniform,
    /// `potentialFoam -writep` before the solver.
    PotentialFlow,
}

impl InitialCondition {
    pub const ALL: [InitialCondition; 2] =
        [InitialCondition::Uniform, InitialCondition::PotentialFlow];

    pub fn is_uniform(&self) -> bool {
        *self == InitialCondition::Uniform
    }

    /// The choice as Case Setup shows it.
    pub fn label(self) -> &'static str {
        match self {
            InitialCondition::Uniform => "Uniform (the inflow values everywhere)",
            InitialCondition::PotentialFlow => "Potential flow (potentialFoam before the solver)",
        }
    }

    /// The change-history value.
    pub fn history_value(self) -> &'static str {
        match self {
            InitialCondition::Uniform => "Uniform",
            InitialCondition::PotentialFlow => "Potential flow",
        }
    }

    pub fn from_history_value(value: &str) -> Option<InitialCondition> {
        Self::ALL.into_iter().find(|c| c.history_value() == value)
    }

    /// The program (and its arguments, the case folder as the solver sees it last) to run on
    /// the case before the solver, if any.
    pub fn pre_solve_command(self, case_dir_arg: &str) -> Option<(&'static str, Vec<String>)> {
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
        }
    }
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
        assert_eq!(InitialCondition::Uniform.pre_solve_command("/c"), None);
        assert_eq!(
            InitialCondition::PotentialFlow.pre_solve_command("/mnt/c/case"),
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
}
