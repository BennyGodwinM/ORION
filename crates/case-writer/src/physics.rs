//! PHY-01: the physics wizard's choices (physics type, time treatment, turbulence approach) and
//! the OpenFOAM solver each combination gives, in both supported distributions: the ESI
//! OpenFOAM v2406 application, and the OpenFOAM 11 `foamRun` solver module. A combination
//! that makes no physical sense (LES or DES in a steady run; a steady VoF, particle or
//! combustion run) gives no solver but the reason and the fix.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhysicsType {
    Incompressible,
    Compressible,
    Hypersonic,
    Multiphase,
    HeatTransfer,
    Combustion,
    Particles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeTreatment {
    Steady,
    Transient,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurbulenceApproach {
    Laminar,
    Rans,
    Les,
    Des,
}

impl PhysicsType {
    pub const ALL: [PhysicsType; 7] = [
        PhysicsType::Incompressible,
        PhysicsType::Compressible,
        PhysicsType::Hypersonic,
        PhysicsType::Multiphase,
        PhysicsType::HeatTransfer,
        PhysicsType::Combustion,
        PhysicsType::Particles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PhysicsType::Incompressible => "Incompressible",
            PhysicsType::Compressible => "Compressible",
            PhysicsType::Hypersonic => "Hypersonic",
            PhysicsType::Multiphase => "Multiphase (free surface)",
            PhysicsType::HeatTransfer => "Heat transfer (buoyant)",
            PhysicsType::Combustion => "Combustion",
            PhysicsType::Particles => "Particles",
        }
    }
}

impl TimeTreatment {
    pub const ALL: [TimeTreatment; 2] = [TimeTreatment::Steady, TimeTreatment::Transient];

    pub fn label(self) -> &'static str {
        match self {
            TimeTreatment::Steady => "Steady",
            TimeTreatment::Transient => "Transient",
        }
    }
}

impl TurbulenceApproach {
    pub const ALL: [TurbulenceApproach; 4] = [
        TurbulenceApproach::Laminar,
        TurbulenceApproach::Rans,
        TurbulenceApproach::Les,
        TurbulenceApproach::Des,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TurbulenceApproach::Laminar => "Laminar",
            TurbulenceApproach::Rans => "RANS",
            TurbulenceApproach::Les => "LES",
            TurbulenceApproach::Des => "DES",
        }
    }

    /// The `simulationType` of `momentumTransport` (`turbulenceProperties` in v2406). DES
    /// models (such as `SpalartAllmarasDDES`) are LES-type models.
    pub fn simulation_type(self) -> &'static str {
        match self {
            TurbulenceApproach::Laminar => "laminar",
            TurbulenceApproach::Rans => "RAS",
            TurbulenceApproach::Les | TurbulenceApproach::Des => "LES",
        }
    }
}

/// One wizard answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PhysicsChoice {
    pub physics: PhysicsType,
    pub time: TimeTreatment,
    pub turbulence: TurbulenceApproach,
}

/// The solver a valid combination gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverChoice {
    /// The ESI OpenFOAM v2406 application.
    pub v2406: &'static str,
    /// The OpenFOAM 11 `foamRun -solver` module.
    pub of11_module: &'static str,
    pub simulation_type: &'static str,
    /// Something the user should know (a steady state reached by time marching).
    pub note: Option<&'static str>,
    /// Whether ORION writes this kind of case today.
    pub orion_writes: bool,
}

/// Every v2406 application [`solver_for`] can name (all in the v2406 `$FOAM_APPBIN`).
pub const V2406_SOLVERS: [&str; 10] = [
    "simpleFoam",
    "pimpleFoam",
    "rhoSimpleFoam",
    "rhoPimpleFoam",
    "rhoCentralFoam",
    "interFoam",
    "buoyantSimpleFoam",
    "buoyantPimpleFoam",
    "reactingFoam",
    "DPMFoam",
];

/// Every OpenFOAM 11 solver module [`solver_for`] can name (all `Foam::solvers` classes of
/// OpenFOAM 11, run by `foamRun`).
pub const OF11_MODULES: [&str; 6] = [
    "incompressibleFluid",
    "fluid",
    "shockFluid",
    "incompressibleVoF",
    "multicomponentFluid",
    "incompressibleDenseParticleFluid",
];

/// The solver `choice` gives, or why the combination is not valid and what to choose instead.
pub fn solver_for(choice: PhysicsChoice) -> Result<SolverChoice, String> {
    use PhysicsType as P;
    use TimeTreatment as T;
    use TurbulenceApproach as Tu;
    let steady = choice.time == T::Steady;
    if steady && matches!(choice.turbulence, Tu::Les | Tu::Des) {
        return Err(format!(
            "{} resolves unsteady eddies, so it needs a transient run. Choose Transient, or \
             RANS for a steady run.",
            choice.turbulence.label()
        ));
    }
    if steady && matches!(choice.physics, P::Multiphase | P::Combustion | P::Particles) {
        return Err(format!(
            "{} flows are solved in time in OpenFOAM, so there is no steady solver. Choose \
             Transient.",
            choice.physics.label()
        ));
    }
    let (v2406, of11_module, note) = match (choice.physics, steady) {
        (P::Incompressible, true) => ("simpleFoam", "incompressibleFluid", None),
        (P::Incompressible, false) => ("pimpleFoam", "incompressibleFluid", None),
        (P::Compressible, true) => ("rhoSimpleFoam", "fluid", None),
        (P::Compressible, false) => ("rhoPimpleFoam", "fluid", None),
        (P::Hypersonic, s) => (
            "rhoCentralFoam",
            "shockFluid",
            s.then_some(
                "The density-based shock solver marches in time; a steady result is the end of \
                 that march, judged by the residuals and coefficients settling.",
            ),
        ),
        (P::HeatTransfer, true) => ("buoyantSimpleFoam", "fluid", None),
        (P::HeatTransfer, false) => ("buoyantPimpleFoam", "fluid", None),
        (P::Multiphase, _) => ("interFoam", "incompressibleVoF", None),
        (P::Combustion, _) => ("reactingFoam", "multicomponentFluid", None),
        (P::Particles, _) => ("DPMFoam", "incompressibleDenseParticleFluid", None),
    };
    Ok(SolverChoice {
        v2406,
        of11_module,
        simulation_type: choice.turbulence.simulation_type(),
        note,
        orion_writes: choice.physics == P::Incompressible
            && steady
            && matches!(choice.turbulence, Tu::Rans),
    })
}

/// Every combination of the wizard's three questions.
pub fn all_choices() -> Vec<PhysicsChoice> {
    let mut out = Vec::new();
    for physics in PhysicsType::ALL {
        for time in TimeTreatment::ALL {
            for turbulence in TurbulenceApproach::ALL {
                out.push(PhysicsChoice {
                    physics,
                    time,
                    turbulence,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PHY-01: the table of all 56 combinations: each gives a solver that is in both
    /// distributions' solver lists, with a simulationType that matches its turbulence
    /// approach, or (for the 20 that make no sense) no solver and a reason that names the fix.
    /// Only steady incompressible RANS is written by ORION today.
    #[test]
    fn test_phy_01_every_combination_gives_a_valid_solver_or_a_reason() {
        use PhysicsType as P;
        use TimeTreatment as T;
        use TurbulenceApproach as Tu;
        let expected: &[(P, T, &str, &str)] = &[
            (
                P::Incompressible,
                T::Steady,
                "simpleFoam",
                "incompressibleFluid",
            ),
            (
                P::Incompressible,
                T::Transient,
                "pimpleFoam",
                "incompressibleFluid",
            ),
            (P::Compressible, T::Steady, "rhoSimpleFoam", "fluid"),
            (P::Compressible, T::Transient, "rhoPimpleFoam", "fluid"),
            (P::Hypersonic, T::Steady, "rhoCentralFoam", "shockFluid"),
            (P::Hypersonic, T::Transient, "rhoCentralFoam", "shockFluid"),
            (P::HeatTransfer, T::Steady, "buoyantSimpleFoam", "fluid"),
            (P::HeatTransfer, T::Transient, "buoyantPimpleFoam", "fluid"),
            (
                P::Multiphase,
                T::Transient,
                "interFoam",
                "incompressibleVoF",
            ),
            (
                P::Combustion,
                T::Transient,
                "reactingFoam",
                "multicomponentFluid",
            ),
            (
                P::Particles,
                T::Transient,
                "DPMFoam",
                "incompressibleDenseParticleFluid",
            ),
        ];
        let all = all_choices();
        assert_eq!(all.len(), 7 * 2 * 4);
        let (mut valid, mut invalid, mut written) = (0, 0, 0);
        for c in all {
            match solver_for(c) {
                Ok(s) => {
                    valid += 1;
                    assert!(V2406_SOLVERS.contains(&s.v2406), "{c:?}");
                    assert!(OF11_MODULES.contains(&s.of11_module), "{c:?}");
                    let row = expected
                        .iter()
                        .find(|(p, t, ..)| *p == c.physics && *t == c.time)
                        .unwrap_or_else(|| panic!("{c:?} has no expected row"));
                    assert_eq!((s.v2406, s.of11_module), (row.2, row.3), "{c:?}");
                    let want = match c.turbulence {
                        Tu::Laminar => "laminar",
                        Tu::Rans => "RAS",
                        Tu::Les | Tu::Des => "LES",
                    };
                    assert_eq!(s.simulation_type, want);
                    if s.orion_writes {
                        written += 1;
                        assert_eq!(
                            (c.physics, c.time, c.turbulence),
                            (P::Incompressible, T::Steady, Tu::Rans)
                        );
                    }
                }
                Err(reason) => {
                    invalid += 1;
                    assert_eq!(c.time, T::Steady, "{c:?}");
                    assert!(reason.contains("Choose"), "{reason}");
                }
            }
        }
        // Steady: 7 physics x 2 (LES, DES) = 14 eddy-resolving, plus 3 transient-only physics
        // x 2 (laminar, RANS) = 6.
        assert_eq!(invalid, 20);
        assert_eq!(valid, 36);
        assert_eq!(written, 1);
    }
}
