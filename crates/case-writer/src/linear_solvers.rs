//! PHY-19: presets for the linear solvers and their tolerances, written into `fvSolution`
//! `solvers`. Standard is the safe default for the steady incompressible RANS family (what every
//! case wrote before PHY-19): GAMG for the pressure, a symmetric Gauss-Seidel smoother for the
//! velocity and turbulence fields. Each preset converges the pitzDaily reference case with no
//! edits on both OpenFOAM v2406 and OpenFOAM 11.

use serde::{Deserialize, Serialize};

/// The change-history field of the choice.
// not-ui-text-block: change-history field name
pub const LINEAR_SOLVERS_FIELD: &str = "Linear solvers";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinearSolverPreset {
    /// GAMG (p), smoothSolver symGaussSeidel (U, turbulence); p 1e-6 relTol 0.1, others 1e-8
    /// relTol 0.1.
    #[default]
    Standard,
    /// Krylov solvers: PCG with DIC (p), PBiCGStab with DILU (U, turbulence). Slower per
    /// iteration, robust on poor meshes.
    Krylov,
    /// Standard solvers, each solve converged further: p 1e-7 relTol 0.01, others 1e-9 relTol
    /// 0.01.
    Tight,
}

/// One field's solver entry.
struct Entry {
    solver: &'static str,
    preconditioner_or_smoother: (&'static str, &'static str),
    tolerance: &'static str,
    rel_tol: &'static str,
}

impl LinearSolverPreset {
    pub const ALL: [LinearSolverPreset; 3] = [
        LinearSolverPreset::Standard,
        LinearSolverPreset::Krylov,
        LinearSolverPreset::Tight,
    ];

    pub fn is_standard(&self) -> bool {
        *self == LinearSolverPreset::Standard
    }

    /// The preset as Case Setup shows it.
    pub fn label(self) -> &'static str {
        match self {
            LinearSolverPreset::Standard => {
                ui_text::tr!("case_writer.linear_solvers.standard_gamg_and_smoothsolver")
            }
            LinearSolverPreset::Krylov => {
                ui_text::tr!("case_writer.linear_solvers.krylov_pcg_and_pbicgstab")
            }
            LinearSolverPreset::Tight => {
                ui_text::tr!("case_writer.linear_solvers.tight_tolerances")
            }
        }
    }

    /// What the preset is for, shown under the choice.
    pub fn description(self) -> &'static str {
        match self {
            LinearSolverPreset::Standard => {
                ui_text::tr!("case_writer.linear_solvers.the_safe_default_gamg_for_p")
            }
            LinearSolverPreset::Krylov => {
                ui_text::tr!("case_writer.linear_solvers.pcg_with_dic_for_p_pbicgstab")
            }
            LinearSolverPreset::Tight => {
                ui_text::tr!("case_writer.linear_solvers.the_standard_solvers_converged_further")
            }
        }
    }

    /// The change-history value.
    // not-ui-text-block: saved change-history value
    pub fn history_value(self) -> &'static str {
        match self {
            LinearSolverPreset::Standard => "Standard",
            LinearSolverPreset::Krylov => "Krylov",
            LinearSolverPreset::Tight => "Tight",
        }
    }

    pub fn from_history_value(value: &str) -> Option<LinearSolverPreset> {
        Self::ALL.into_iter().find(|p| p.history_value() == value)
    }

    fn pressure(self) -> Entry {
        match self {
            LinearSolverPreset::Standard => Entry {
                solver: "GAMG",
                preconditioner_or_smoother: ("smoother", "GaussSeidel"),
                tolerance: "1e-06",
                rel_tol: "0.1",
            },
            LinearSolverPreset::Krylov => Entry {
                solver: "PCG",
                preconditioner_or_smoother: ("preconditioner", "DIC"),
                tolerance: "1e-06",
                rel_tol: "0.1",
            },
            LinearSolverPreset::Tight => Entry {
                solver: "GAMG",
                preconditioner_or_smoother: ("smoother", "GaussSeidel"),
                tolerance: "1e-07",
                rel_tol: "0.01",
            },
        }
    }

    fn transported(self) -> Entry {
        match self {
            LinearSolverPreset::Standard => Entry {
                solver: "smoothSolver",
                preconditioner_or_smoother: ("smoother", "symGaussSeidel"),
                tolerance: "1e-08",
                rel_tol: "0.1",
            },
            LinearSolverPreset::Krylov => Entry {
                solver: "PBiCGStab",
                preconditioner_or_smoother: ("preconditioner", "DILU"),
                tolerance: "1e-08",
                rel_tol: "0.1",
            },
            LinearSolverPreset::Tight => Entry {
                solver: "smoothSolver",
                preconditioner_or_smoother: ("smoother", "symGaussSeidel"),
                tolerance: "1e-09",
                rel_tol: "0.01",
            },
        }
    }

    /// The `solvers` entries for p and for each transported field (U, then `fields`), in
    /// `fvSolution`'s indentation.
    pub fn solvers_text(self, fields: &[&str]) -> String {
        let write = |field: &str, e: Entry| {
            format!(
                "    {field}\n    {{\n        solver {};\n        {} {};\n        tolerance {};\n        relTol {};\n    }}\n",
                e.solver,
                e.preconditioner_or_smoother.0,
                e.preconditioner_or_smoother.1,
                e.tolerance,
                e.rel_tol
            )
        };
        let mut out = write("p", self.pressure());
        for field in std::iter::once("U").chain(fields.iter().copied()) {
            out.push_str(&write(field, self.transported()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PHY-19: Standard writes exactly what every case wrote before the presets existed.
    #[test]
    fn test_phy_19_standard_is_the_old_text() {
        let old = "    p\n    {\n        solver GAMG;\n        smoother GaussSeidel;\n        tolerance 1e-06;\n        relTol 0.1;\n    }\n    U\n    {\n        solver smoothSolver;\n        smoother symGaussSeidel;\n        tolerance 1e-08;\n        relTol 0.1;\n    }\n    k\n    {\n        solver smoothSolver;\n        smoother symGaussSeidel;\n        tolerance 1e-08;\n        relTol 0.1;\n    }\n";
        assert_eq!(LinearSolverPreset::Standard.solvers_text(&["k"]), old);
        let krylov = LinearSolverPreset::Krylov.solvers_text(&["k", "omega"]);
        assert!(krylov.contains("solver PCG;\n        preconditioner DIC;"));
        assert_eq!(krylov.matches("solver PBiCGStab;").count(), 3);
        for p in LinearSolverPreset::ALL {
            assert_eq!(
                LinearSolverPreset::from_history_value(p.history_value()),
                Some(p)
            );
        }
    }
}
