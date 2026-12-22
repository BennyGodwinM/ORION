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
pub const V2406_SOLVERS: [&str; 11] = [
    "icoFoam",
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
        // A laminar transient incompressible run is the PISO solver `icoFoam`.
        (P::Incompressible, false) if choice.turbulence == Tu::Laminar => {
            ("icoFoam", "incompressibleFluid", None)
        }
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
        orion_writes: crate::wizard_state::SolverFamily::for_physics(choice).is_some(),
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
                    // A laminar transient incompressible run is the PISO solver `icoFoam`.
                    let want_solver = if (c.physics, c.time, c.turbulence)
                        == (P::Incompressible, T::Transient, Tu::Laminar)
                    {
                        "icoFoam"
                    } else {
                        row.2
                    };
                    assert_eq!((s.v2406, s.of11_module), (want_solver, row.3), "{c:?}");
                    let want = match c.turbulence {
                        Tu::Laminar => "laminar",
                        Tu::Rans => "RAS",
                        Tu::Les | Tu::Des => "LES",
                    };
                    assert_eq!(s.simulation_type, want);
                    if s.orion_writes {
                        written += 1;
                        assert!(
                            (matches!(c.physics, P::Incompressible | P::Compressible)
                                && c.turbulence == Tu::Rans)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::Incompressible, T::Transient, Tu::Laminar)
                                || (c.physics, c.turbulence) == (P::Hypersonic, Tu::Laminar)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::HeatTransfer, T::Transient, Tu::Rans)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::Multiphase, T::Transient, Tu::Laminar)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::Combustion, T::Transient, Tu::Laminar)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::Incompressible, T::Transient, Tu::Les)
                                || (c.physics, c.time, c.turbulence)
                                    == (P::Incompressible, T::Transient, Tu::Des),
                            "{c:?}"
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
        // PHY-10: steady and transient, incompressible and compressible RANS, and laminar
        // transient incompressible (icoFoam), and laminar hypersonic (rhoCentralFoam, steady or
        // transient: it marches in time either way), and transient buoyant RANS
        // (buoyantPimpleFoam), and laminar transient free-surface flow (interFoam), and PHY-03
        // transient incompressible LES (pimpleFoam), PHY-04 transient incompressible DES, and
        // laminar transient combustion (reactingFoam).
        assert_eq!(written, 12);
    }
}

/// PHY-11: Help Me Choose: the flow's speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlowSpeed {
    /// Very slow or very small (Reynolds number below about 2,000): the flow stays laminar.
    Creeping,
    /// Mach number below 0.3.
    LowSpeed,
    /// Mach 0.3 to 1.2.
    Transonic,
    /// Mach 1.2 to 5.
    Supersonic,
    /// Mach 5 and above.
    Hypersonic,
}

/// PHY-11: the geometry and what is in the flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlowGeometry {
    /// Flow around a body (wing, aircraft, vehicle).
    ExternalBody,
    /// Flow inside a duct, intake, nozzle or room.
    Internal,
    /// Two liquids or a liquid and a gas with a free surface (sloshing, ditching, waves).
    FreeSurface,
    /// Burning fuel (a combustor, a burner).
    Combustor,
    /// Particles or droplets carried by the flow (sand, ice crystals, spray).
    ParticleLaden,
}

/// PHY-11: whether the flow is expected to settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Behaviour {
    /// It settles to a steady state (attached flow, cruise).
    Steady,
    /// It keeps changing (vortex shedding, massive separation, start-up).
    Unsteady,
}

/// PHY-11: what the user wants to learn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Goal {
    /// Integrated forces and moments (lift, drag, pitching moment).
    Forces,
    /// Surface pressures and flow patterns.
    Pressures,
    /// Unsteady loads, buffet, noise sources.
    UnsteadyLoads,
    /// Heat transfer, temperatures, buoyant flow.
    HeatTransfer,
}

/// PHY-11: the compute available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Compute {
    /// A laptop or desktop (up to about 8 cores).
    Desktop,
    /// A workstation (about 16 to 64 cores).
    Workstation,
    /// A cluster (hundreds of cores).
    Cluster,
}

/// PHY-11: the answers to Help Me Choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HelpAnswers {
    pub speed: FlowSpeed,
    pub geometry: FlowGeometry,
    pub behaviour: Behaviour,
    pub goal: Goal,
    pub compute: Compute,
}

/// PHY-11: a recommendation and the reasons for each part of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Recommendation {
    pub choice: PhysicsChoice,
    pub reasons: Vec<String>,
}

/// PHY-11: the recommended physics, time treatment and turbulence approach for `a`, each with
/// its reason. Always a valid combination (`solver_for` gives a solver).
pub fn recommend(a: HelpAnswers) -> Recommendation {
    use PhysicsType as P;
    let mut reasons = Vec::new();
    let physics = match (a.geometry, a.speed, a.goal) {
        (FlowGeometry::FreeSurface, ..) => {
            reasons.push("A free surface needs a volume-of-fluid multiphase solver.".into());
            P::Multiphase
        }
        (FlowGeometry::Combustor, ..) => {
            reasons.push("Burning fuel needs a reacting multicomponent solver.".into());
            P::Combustion
        }
        (FlowGeometry::ParticleLaden, ..) => {
            reasons.push("Particles carried by the flow need a Lagrangian particle solver.".into());
            P::Particles
        }
        (_, FlowSpeed::Hypersonic, _) => {
            reasons.push(
                "At Mach 5 and above strong shocks need the density-based shock solver.".into(),
            );
            P::Hypersonic
        }
        (_, FlowSpeed::Transonic | FlowSpeed::Supersonic, _) => {
            reasons.push(
                "Above Mach 0.3 the density changes matter, so the flow is compressible.".into(),
            );
            P::Compressible
        }
        (_, _, Goal::HeatTransfer) => {
            reasons
                .push("Heat transfer at low speed needs the energy equation with buoyancy.".into());
            P::HeatTransfer
        }
        _ => {
            reasons.push("Below Mach 0.3 the flow can be treated as incompressible.".into());
            P::Incompressible
        }
    };
    let transient_only = matches!(physics, P::Multiphase | P::Combustion | P::Particles);
    let unsteady = a.behaviour == Behaviour::Unsteady || a.goal == Goal::UnsteadyLoads;
    let time = if transient_only {
        reasons.push(format!("{} flows are solved in time.", physics.label()));
        TimeTreatment::Transient
    } else if unsteady {
        reasons.push(
            "The flow keeps changing (or its unsteady loads are wanted), so it is solved in \
             time."
                .into(),
        );
        TimeTreatment::Transient
    } else {
        reasons.push("The flow settles, so a steady solution gives the answer fastest.".into());
        TimeTreatment::Steady
    };
    let turbulence = if a.speed == FlowSpeed::Creeping {
        reasons.push("At a Reynolds number below about 2,000 the flow stays laminar.".into());
        TurbulenceApproach::Laminar
    } else if time == TimeTreatment::Transient
        && a.goal == Goal::UnsteadyLoads
        && a.compute != Compute::Desktop
    {
        if a.geometry == FlowGeometry::ExternalBody && a.compute != Compute::Cluster {
            reasons.push(
                "Unsteady loads on a body: DES resolves the separated eddies and models the \
                 attached boundary layers, which a workstation can afford."
                    .into(),
            );
            TurbulenceApproach::Des
        } else if a.geometry == FlowGeometry::ExternalBody {
            reasons.push(
                "Unsteady loads on a body with a cluster: DES still, because resolving the \
                 attached boundary layers of a full body with LES is far too costly."
                    .into(),
            );
            TurbulenceApproach::Des
        } else {
            reasons.push(
                "Unsteady loads inside a bounded flow: LES resolves the eddies that make them."
                    .into(),
            );
            TurbulenceApproach::Les
        }
    } else {
        reasons.push(if a.goal == Goal::UnsteadyLoads {
            "RANS (unsteady): eddy-resolving models need more than a desktop.".to_string()
        } else {
            "RANS gives forces, pressures and heat transfer at an affordable cost.".to_string()
        });
        TurbulenceApproach::Rans
    };
    Recommendation {
        choice: PhysicsChoice {
            physics,
            time,
            turbulence,
        },
        reasons,
    }
}

#[cfg(test)]
mod help_tests {
    use super::*;

    /// PHY-11: 20 scripted scenarios with best-practice answers (the solver a CFD engineer
    /// would pick for each); at least 18 recommendations name the expected solver, each gives a
    /// reason per decision, and every recommendation is a valid combination.
    #[test]
    fn test_phy_11_twenty_scripted_scenarios() {
        use Behaviour::*;
        use Compute::*;
        use FlowGeometry::*;
        use FlowSpeed::*;
        use Goal::*;
        let s = |speed, geometry, behaviour, goal, compute| HelpAnswers {
            speed,
            geometry,
            behaviour,
            goal,
            compute,
        };
        let scenarios: [(&str, HelpAnswers, &str); 20] = [
            (
                "Low-speed wing polar",
                s(LowSpeed, ExternalBody, Steady, Forces, Desktop),
                "simpleFoam",
            ),
            (
                "Car drag",
                s(LowSpeed, ExternalBody, Steady, Forces, Workstation),
                "simpleFoam",
            ),
            (
                "Duct pressure drop",
                s(LowSpeed, Internal, Steady, Pressures, Desktop),
                "simpleFoam",
            ),
            (
                "Cylinder vortex shedding URANS",
                s(LowSpeed, ExternalBody, Unsteady, Forces, Desktop),
                "pimpleFoam",
            ),
            (
                "Bluff-body buffet on a workstation",
                s(LowSpeed, ExternalBody, Unsteady, UnsteadyLoads, Workstation),
                "pimpleFoam",
            ),
            (
                "Cavity acoustics on a cluster",
                s(LowSpeed, Internal, Unsteady, UnsteadyLoads, Cluster),
                "pimpleFoam",
            ),
            (
                "Transonic airliner cruise",
                s(Transonic, ExternalBody, Steady, Forces, Workstation),
                "rhoSimpleFoam",
            ),
            (
                "Supersonic intake",
                s(Supersonic, Internal, Steady, Pressures, Workstation),
                "rhoSimpleFoam",
            ),
            (
                "Transonic buffet",
                s(Transonic, ExternalBody, Unsteady, UnsteadyLoads, Cluster),
                "rhoPimpleFoam",
            ),
            (
                "Supersonic missile fin forces",
                s(Supersonic, ExternalBody, Steady, Forces, Desktop),
                "rhoSimpleFoam",
            ),
            (
                "Re-entry capsule",
                s(Hypersonic, ExternalBody, Steady, Forces, Workstation),
                "rhoCentralFoam",
            ),
            (
                "Hypersonic inlet start-up",
                s(Hypersonic, Internal, Unsteady, Pressures, Cluster),
                "rhoCentralFoam",
            ),
            (
                "Avionics bay cooling",
                s(LowSpeed, Internal, Steady, HeatTransfer, Desktop),
                "buoyantSimpleFoam",
            ),
            (
                "Cabin fire plume",
                s(LowSpeed, Internal, Unsteady, HeatTransfer, Workstation),
                "buoyantPimpleFoam",
            ),
            (
                "Fuel tank sloshing",
                s(LowSpeed, FreeSurface, Unsteady, Pressures, Desktop),
                "interFoam",
            ),
            (
                "Seaplane ditching",
                s(LowSpeed, FreeSurface, Unsteady, Forces, Cluster),
                "interFoam",
            ),
            (
                "Gas turbine combustor",
                s(LowSpeed, Combustor, Unsteady, HeatTransfer, Cluster),
                "reactingFoam",
            ),
            (
                "Sand ingestion in an intake",
                s(LowSpeed, ParticleLaden, Unsteady, Pressures, Workstation),
                "DPMFoam",
            ),
            (
                "Micro air vehicle at Re 1000",
                s(Creeping, ExternalBody, Steady, Forces, Desktop),
                "simpleFoam",
            ),
            (
                "Ice crystal icing",
                s(LowSpeed, ParticleLaden, Steady, Forces, Desktop),
                "DPMFoam",
            ),
        ];
        let mut right = 0;
        for (name, answers, expected) in scenarios {
            let r = recommend(answers);
            let solver = solver_for(r.choice).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(r.reasons.len(), 3, "{name}: one reason per decision");
            if solver.v2406 == expected {
                right += 1;
            } else {
                eprintln!("{name}: got {}, expected {expected}", solver.v2406);
            }
        }
        assert!(right >= 18, "{right} of 20");
        // The turbulence choices behind them.
        let buffet = recommend(s(
            LowSpeed,
            ExternalBody,
            Unsteady,
            UnsteadyLoads,
            Workstation,
        ));
        assert_eq!(buffet.choice.turbulence, TurbulenceApproach::Des);
        let cavity = recommend(s(LowSpeed, Internal, Unsteady, UnsteadyLoads, Cluster));
        assert_eq!(cavity.choice.turbulence, TurbulenceApproach::Les);
        let mav = recommend(s(Creeping, ExternalBody, Steady, Forces, Desktop));
        assert_eq!(mav.choice.turbulence, TurbulenceApproach::Laminar);
    }

    /// PHY-11: every one of the 5 x 5 x 2 x 4 x 3 answer sets gives a valid combination.
    #[test]
    fn test_phy_11_every_answer_set_gives_a_valid_combination() {
        use Behaviour as B;
        use Compute as C;
        use FlowGeometry as G;
        use FlowSpeed as S;
        use Goal as Go;
        for speed in [
            S::Creeping,
            S::LowSpeed,
            S::Transonic,
            S::Supersonic,
            S::Hypersonic,
        ] {
            for geometry in [
                G::ExternalBody,
                G::Internal,
                G::FreeSurface,
                G::Combustor,
                G::ParticleLaden,
            ] {
                for behaviour in [B::Steady, B::Unsteady] {
                    for goal in [
                        Go::Forces,
                        Go::Pressures,
                        Go::UnsteadyLoads,
                        Go::HeatTransfer,
                    ] {
                        for compute in [C::Desktop, C::Workstation, C::Cluster] {
                            let a = HelpAnswers {
                                speed,
                                geometry,
                                behaviour,
                                goal,
                                compute,
                            };
                            assert!(solver_for(recommend(a).choice).is_ok(), "{a:?}");
                        }
                    }
                }
            }
        }
    }
}
