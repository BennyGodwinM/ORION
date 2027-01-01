//! The Case Setup Wizard's state and validation. TOR-03-gpGbgWg / TOR-03-tJKl1WO /
//! TOR-03-IKDRVS2 / TOR-03-sQ3UyPe / TOR-03-uvQrkP0 / TOR-03-2PuprqL.
//!
//! Every physical input is kept as the raw text the user typed (never silently erased or
//! replaced by a default) and is parsed and validated on demand: a missing, non-numeric,
//! non-finite, or out-of-range value is an explicit `FieldError` naming the problem and the fix.

use crate::is_valid_openfoam_word;
use crate::units::{LengthUnit, Quantity, UnitSystem};

/// PHY-10 / PHY-02: the solver families Case Setup writes a complete case for. The first was the
/// MVP's only family; the transient and compressible families each write their own case
/// (`dict_writer::write_case`), runnable unedited by OpenFOAM v2406 (the application named
/// here) and OpenFOAM 11 (`foamRun -solver <module>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SolverFamily {
    SteadyIncompressibleRans,
    /// `pimpleFoam` / OpenFOAM 11 `incompressibleFluid`, marched in time (PIMPLE).
    TransientIncompressibleRans,
    /// `rhoSimpleFoam` / OpenFOAM 11 `fluid`, steady, perfect gas.
    SteadyCompressibleRans,
    /// `rhoPimpleFoam` / OpenFOAM 11 `fluid`, marched in time, perfect gas.
    TransientCompressibleRans,
    /// `icoFoam` (OpenFOAM 11 `incompressibleFluid` with laminar momentum transport): laminar
    /// transient incompressible flow with the PISO loop, no turbulence model.
    TransientIncompressibleLaminar,
    /// `rhoCentralFoam` (OpenFOAM 11 `shockFluid`): the density-based central-scheme solver for
    /// supersonic and hypersonic flow, laminar (no turbulence model), perfect gas, marched in
    /// time.
    TransientDensityBasedLaminar,
    /// `buoyantPimpleFoam` (OpenFOAM 11 `fluid`): transient compressible RANS with gravity,
    /// solving `p_rgh` (the pressure less the hydrostatic part) and the enthalpy.
    TransientBuoyantRans,
    /// `interFoam` (OpenFOAM 11 `incompressibleVoF`): laminar, transient flow of water and air
    /// with a free surface (volume of fluid), gravity and surface tension.
    TransientVofLaminar,
    /// `reactingFoam` (OpenFOAM 11 `multicomponentFluid`): laminar, transient flow of a
    /// reacting gas mixture (one-step methane combustion, finite-rate Arrhenius chemistry).
    TransientReactingLaminar,
    /// PHY-03: large-eddy simulation, `pimpleFoam` (OpenFOAM 11 `incompressibleFluid`) with an
    /// LES sub-grid-scale model: resolves the large eddies in time, so it needs a time step from
    /// a Courant target of 1 or less and an averaging start time.
    TransientIncompressibleLes,
    /// PHY-04: detached-eddy simulation, `pimpleFoam` with a DES, DDES or IDDES model built on
    /// the Spalart-Allmaras or the k-omega SST RANS model: RANS in the boundary layer, LES in
    /// the separated region.
    TransientIncompressibleDes,
}

impl SolverFamily {
    /// Every family, in the order the selector lists them.
    pub const ALL: [SolverFamily; 11] = [
        SolverFamily::SteadyIncompressibleRans,
        SolverFamily::TransientIncompressibleRans,
        SolverFamily::SteadyCompressibleRans,
        SolverFamily::TransientCompressibleRans,
        SolverFamily::TransientIncompressibleLaminar,
        SolverFamily::TransientDensityBasedLaminar,
        SolverFamily::TransientBuoyantRans,
        SolverFamily::TransientVofLaminar,
        SolverFamily::TransientReactingLaminar,
        SolverFamily::TransientIncompressibleLes,
        SolverFamily::TransientIncompressibleDes,
    ];

    /// UIX-03: whether this family is the one the physics wizard's answers call for, so the
    /// Case Setup screen offers it (and its controls) only for those answers.
    pub fn fits(self, choice: crate::physics::PhysicsChoice) -> bool {
        SolverFamily::for_physics(choice) == Some(self)
    }

    /// The families that fit `choice`, in list order.
    pub fn fitting(choice: crate::physics::PhysicsChoice) -> Vec<SolverFamily> {
        Self::ALL.into_iter().filter(|f| f.fits(choice)).collect()
    }

    pub fn label(&self) -> &'static str {
        match self {
            SolverFamily::SteadyIncompressibleRans => {
                ui_text::tr!("case_writer.wizard_state.steady_incompressible_rans_simplefoam")
            }
            SolverFamily::TransientIncompressibleRans => {
                ui_text::tr!("case_writer.wizard_state.transient_incompressible_rans_pimplefoam")
            }
            SolverFamily::SteadyCompressibleRans => {
                ui_text::tr!("case_writer.wizard_state.steady_compressible_rans_rhosimplefoam")
            }
            SolverFamily::TransientCompressibleRans => {
                ui_text::tr!("case_writer.wizard_state.transient_compressible_rans_rhopimplefoam")
            }
            SolverFamily::TransientIncompressibleLaminar => {
                ui_text::tr!("case_writer.wizard_state.transient_incompressible_laminar_icofoam")
            }
            SolverFamily::TransientDensityBasedLaminar => {
                ui_text::tr!("case_writer.wizard_state.transient_hypersonic_laminar")
            }
            SolverFamily::TransientBuoyantRans => {
                ui_text::tr!("case_writer.wizard_state.transient_buoyant_rans_buoyantpimplefoam")
            }
            SolverFamily::TransientVofLaminar => {
                ui_text::tr!("case_writer.wizard_state.transient_free_surface_laminar_interfoam")
            }
            SolverFamily::TransientReactingLaminar => {
                ui_text::tr!("case_writer.wizard_state.transient_reacting_laminar_reactingfoam")
            }
            SolverFamily::TransientIncompressibleLes => {
                ui_text::tr!("case_writer.wizard_state.transient_incompressible_les_pimplefoam")
            }
            SolverFamily::TransientIncompressibleDes => {
                ui_text::tr!("case_writer.wizard_state.transient_incompressible_des_pimplefoam")
            }
        }
    }

    /// A reacting gas mixture: species mass fractions, finite-rate chemistry and heat release.
    pub fn is_reacting(self) -> bool {
        matches!(self, SolverFamily::TransientReactingLaminar)
    }

    /// The fluid is fixed by the family (water and air, or a methane/air mixture), so no
    /// kinematic viscosity is asked for.
    pub fn has_fixed_fluid(self) -> bool {
        self.is_vof() || self.is_reacting()
    }

    /// PHY-04: detached-eddy simulation (a RANS model near walls, eddies resolved elsewhere).
    pub fn is_des(self) -> bool {
        matches!(self, SolverFamily::TransientIncompressibleDes)
    }

    /// Resolves eddies in time (LES or DES): a Courant target of 1 or less, a second-order time
    /// scheme, a non-dissipative convection scheme and averaged statistics from a chosen time.
    pub fn is_scale_resolving(self) -> bool {
        self.is_les() || self.is_des()
    }

    /// PHY-03: large-eddy simulation: the large eddies are resolved, the small ones modelled by
    /// a sub-grid-scale model (`constant/momentumTransport` `simulationType LES`).
    pub fn is_les(self) -> bool {
        matches!(self, SolverFamily::TransientIncompressibleLes)
    }

    /// Volume of fluid: water and air with a sharp interface (`alpha.water`).
    pub fn is_vof(self) -> bool {
        matches!(self, SolverFamily::TransientVofLaminar)
    }

    /// A gravity vector is an input (constant/g).
    /// (PHY-09: Case Setup shows gravity only for a family that uses it.)
    pub fn uses_gravity(self) -> bool {
        self.is_buoyant() || self.is_vof()
    }

    /// Gravity acts on the flow: the pressure is split into `p_rgh` and the hydrostatic part,
    /// the energy is the enthalpy and a gravity vector is an input.
    pub fn is_buoyant(self) -> bool {
        matches!(self, SolverFamily::TransientBuoyantRans)
    }

    /// Whether the solver can grow and shrink its time step to a Courant limit: `icoFoam`
    /// cannot (every step is the time step the user sets).
    pub fn adjusts_time_step(self) -> bool {
        !matches!(self, SolverFamily::TransientIncompressibleLaminar)
    }

    /// `rhoCentralFoam`: solves the conserved density, momentum and energy with a central flux
    /// scheme instead of a pressure-velocity loop.
    pub fn is_density_based(self) -> bool {
        matches!(self, SolverFamily::TransientDensityBasedLaminar)
    }

    /// No turbulence model: the momentum equation is solved as is, so the turbulence inputs
    /// (intensity, length scale, model, wall treatment) and the turbulence fields do not exist.
    pub fn is_laminar(self) -> bool {
        matches!(
            self,
            SolverFamily::TransientIncompressibleLaminar
                | SolverFamily::TransientDensityBasedLaminar
                | SolverFamily::TransientVofLaminar
                | SolverFamily::TransientReactingLaminar
        )
    }

    /// Marched in time: `Euler` time derivative, a time step and a Courant limit, no
    /// relaxation or residual stop.
    pub fn is_transient(self) -> bool {
        matches!(
            self,
            SolverFamily::TransientIncompressibleRans
                | SolverFamily::TransientCompressibleRans
                | SolverFamily::TransientIncompressibleLaminar
                | SolverFamily::TransientDensityBasedLaminar
                | SolverFamily::TransientBuoyantRans
                | SolverFamily::TransientVofLaminar
                | SolverFamily::TransientReactingLaminar
                | SolverFamily::TransientIncompressibleLes
                | SolverFamily::TransientIncompressibleDes
        )
    }

    /// Solves for density and energy (perfect gas); `p` is the absolute static pressure in Pa,
    /// not the kinematic pressure.
    pub fn is_compressible(self) -> bool {
        matches!(
            self,
            SolverFamily::SteadyCompressibleRans
                | SolverFamily::TransientCompressibleRans
                | SolverFamily::TransientDensityBasedLaminar
                | SolverFamily::TransientBuoyantRans
                | SolverFamily::TransientReactingLaminar
        )
    }

    /// ADV-15: the time-accurate family for a steady one (itself when already transient).
    pub fn transient_counterpart(self) -> SolverFamily {
        match self {
            SolverFamily::SteadyIncompressibleRans => SolverFamily::TransientIncompressibleRans,
            SolverFamily::SteadyCompressibleRans => SolverFamily::TransientCompressibleRans,
            other => other,
        }
    }

    /// ADV-13: the incompressible family with the same time treatment (itself when already
    /// incompressible).
    pub fn incompressible_counterpart(self) -> SolverFamily {
        match self {
            SolverFamily::SteadyCompressibleRans => SolverFamily::SteadyIncompressibleRans,
            SolverFamily::TransientCompressibleRans => SolverFamily::TransientIncompressibleRans,
            other => other,
        }
    }

    /// PHY-13: the Physics answers that call for this family (what `for_physics` maps back to
    /// it), so a family change leaves the answers and the family in agreement.
    pub fn physics_answers(self) -> crate::physics::PhysicsChoice {
        use crate::physics::{
            PhysicsChoice, PhysicsType as P, TimeTreatment as T, TurbulenceApproach as Tu,
        };
        let (physics, time, turbulence) = match self {
            SolverFamily::SteadyIncompressibleRans => (P::Incompressible, T::Steady, Tu::Rans),
            SolverFamily::TransientIncompressibleRans => {
                (P::Incompressible, T::Transient, Tu::Rans)
            }
            SolverFamily::SteadyCompressibleRans => (P::Compressible, T::Steady, Tu::Rans),
            SolverFamily::TransientCompressibleRans => (P::Compressible, T::Transient, Tu::Rans),
            SolverFamily::TransientIncompressibleLaminar => {
                (P::Incompressible, T::Transient, Tu::Laminar)
            }
            SolverFamily::TransientDensityBasedLaminar => {
                (P::Hypersonic, T::Transient, Tu::Laminar)
            }
            SolverFamily::TransientBuoyantRans => (P::HeatTransfer, T::Transient, Tu::Rans),
            SolverFamily::TransientVofLaminar => (P::Multiphase, T::Transient, Tu::Laminar),
            SolverFamily::TransientReactingLaminar => (P::Combustion, T::Transient, Tu::Laminar),
            SolverFamily::TransientIncompressibleLes => (P::Incompressible, T::Transient, Tu::Les),
            SolverFamily::TransientIncompressibleDes => (P::Incompressible, T::Transient, Tu::Des),
        };
        PhysicsChoice {
            physics,
            time,
            turbulence,
        }
    }

    /// The OpenFOAM v2406 application (`controlDict` `application`).
    pub fn v2406_application(self) -> &'static str {
        match self {
            SolverFamily::SteadyIncompressibleRans => "simpleFoam",
            SolverFamily::TransientIncompressibleRans => "pimpleFoam",
            SolverFamily::SteadyCompressibleRans => "rhoSimpleFoam",
            SolverFamily::TransientCompressibleRans => "rhoPimpleFoam",
            SolverFamily::TransientIncompressibleLaminar => "icoFoam",
            SolverFamily::TransientDensityBasedLaminar => "rhoCentralFoam",
            SolverFamily::TransientBuoyantRans => "buoyantPimpleFoam",
            SolverFamily::TransientVofLaminar => "interFoam",
            SolverFamily::TransientReactingLaminar => "reactingFoam",
            SolverFamily::TransientIncompressibleLes | SolverFamily::TransientIncompressibleDes => {
                "pimpleFoam"
            }
        }
    }

    /// The OpenFOAM 11 `foamRun` solver module (`controlDict` `solver`).
    pub fn of11_module(self) -> &'static str {
        if self.is_density_based() {
            "shockFluid"
        } else if self.is_vof() {
            "incompressibleVoF"
        } else if self.is_reacting() {
            "multicomponentFluid"
        } else if self.is_compressible() {
            "fluid"
        } else {
            "incompressibleFluid"
        }
    }

    /// PHY-01: the family a physics-wizard answer maps to, when Case Setup writes it.
    pub fn for_physics(choice: crate::physics::PhysicsChoice) -> Option<SolverFamily> {
        use crate::physics::{PhysicsType as P, TimeTreatment as T, TurbulenceApproach as Tu};
        if (choice.physics, choice.time, choice.turbulence)
            == (P::Incompressible, T::Transient, Tu::Laminar)
        {
            return Some(SolverFamily::TransientIncompressibleLaminar);
        }
        if (choice.physics, choice.time, choice.turbulence)
            == (P::Incompressible, T::Transient, Tu::Les)
        {
            return Some(SolverFamily::TransientIncompressibleLes);
        }
        if (choice.physics, choice.time, choice.turbulence)
            == (P::Incompressible, T::Transient, Tu::Des)
        {
            return Some(SolverFamily::TransientIncompressibleDes);
        }
        if (choice.physics, choice.time, choice.turbulence)
            == (P::Multiphase, T::Transient, Tu::Laminar)
        {
            return Some(SolverFamily::TransientVofLaminar);
        }
        if (choice.physics, choice.time, choice.turbulence)
            == (P::Combustion, T::Transient, Tu::Laminar)
        {
            return Some(SolverFamily::TransientReactingLaminar);
        }
        if (choice.physics, choice.time, choice.turbulence)
            == (P::HeatTransfer, T::Transient, Tu::Rans)
        {
            return Some(SolverFamily::TransientBuoyantRans);
        }
        // Hypersonic: the density-based solver, which marches in time even toward a steady
        // state, laminar (no turbulence model).
        if (choice.physics, choice.turbulence) == (P::Hypersonic, Tu::Laminar) {
            return Some(SolverFamily::TransientDensityBasedLaminar);
        }
        if choice.turbulence != Tu::Rans {
            return None;
        }
        Some(match (choice.physics, choice.time) {
            (P::Incompressible, T::Steady) => SolverFamily::SteadyIncompressibleRans,
            (P::Incompressible, T::Transient) => SolverFamily::TransientIncompressibleRans,
            (P::Compressible, T::Steady) => SolverFamily::SteadyCompressibleRans,
            (P::Compressible, T::Transient) => SolverFamily::TransientCompressibleRans,
            _ => return None,
        })
    }
}

/// TOR-03-uvQrkP0: every non-constraint mesh patch gets one of these roles — the "required
/// field" the TOR means is the role itself (see this epic's Context).
///
/// `Freestream` is for an outer far-field boundary such as the single `domain` patch
/// `blockMeshDict` writes around the whole background box: `freestreamVelocity` /
/// `freestreamPressure` switch per face between inflow and outflow, so one patch can carry both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PatchRole {
    Inlet,
    Outlet,
    Wall,
    Freestream,
}

impl PatchRole {
    pub const ALL: [PatchRole; 4] = [
        PatchRole::Inlet,
        PatchRole::Outlet,
        PatchRole::Wall,
        PatchRole::Freestream,
    ];

    // not-ui-text-block: patch role, saved in history and parsed back
    pub fn label(&self) -> &'static str {
        match self {
            PatchRole::Inlet => "Inlet",
            PatchRole::Outlet => "Outlet",
            PatchRole::Wall => "Wall",
            PatchRole::Freestream => "Freestream",
        }
    }
}

/// Mesh patch types whose field boundary condition is fixed by the mesh itself (every field file
/// must use the same `type` as the patch) — these take no user-chosen role.
pub const CONSTRAINT_PATCH_TYPES: [&str; 6] = [
    "empty",
    "symmetry",
    "symmetryPlane",
    "wedge",
    "cyclic",
    "cyclicAMI",
];

/// One boundary patch of the mesh, as read from `constant/polyMesh/boundary` (or, before a mesh
/// exists, as the meshing step will create it).
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPatch {
    pub name: String,
    /// The polyMesh patch type (`wall`, `patch`, `empty`, …), when known.
    pub patch_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PatchAssignment {
    pub patch_name: String,
    pub mesh_patch_type: Option<String>,
    pub role: Option<PatchRole>,
    /// PHY-14: the velocity (`U`) condition the user chose for this patch; `None` uses the
    /// role's default (`BoundaryField::Velocity.role_default`).
    #[serde(default)]
    pub velocity_condition: Option<FieldCondition>,
    /// PHY-14: the pressure (`p`) condition the user chose; `None` uses the role's default.
    #[serde(default)]
    pub pressure_condition: Option<FieldCondition>,
}

/// PHY-14: the boundary condition types the wizard offers. Which of them a field may use is
/// `BoundaryField::valid_conditions` — a velocity type is never offered for pressure, nor the
/// reverse. Every type is a standard incompressible condition in both OpenFOAM v2406 and
/// OpenFOAM 11, and needs no input beyond the wizard's own (inflow velocity, 0 gauge pressure).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FieldCondition {
    /// `fixedValue`: the inflow velocity for `U`, 0 gauge for `p`.
    FixedValue,
    ZeroGradient,
    NoSlip,
    Slip,
    PressureInletOutletVelocity,
    FreestreamVelocity,
    FreestreamPressure,
    /// `totalPressure` with `p0` 0 gauge.
    TotalPressure,
    /// ADV-16: a wall that moves with the freestream (velocity only, Wall patches only),
    /// written as `fixedValue` at the inflow velocity, so the ground and the freestream have no
    /// relative velocity.
    MovingGround,
}

impl FieldCondition {
    pub const ALL: [FieldCondition; 9] = [
        FieldCondition::FixedValue,
        FieldCondition::ZeroGradient,
        FieldCondition::NoSlip,
        FieldCondition::Slip,
        FieldCondition::PressureInletOutletVelocity,
        FieldCondition::FreestreamVelocity,
        FieldCondition::FreestreamPressure,
        FieldCondition::TotalPressure,
        FieldCondition::MovingGround,
    ];

    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.keyword() == keyword)
    }

    /// The OpenFOAM `type` keyword (`movingGround` is ORION's own name; it is written as
    /// `fixedValue`).
    pub fn keyword(self) -> &'static str {
        match self {
            FieldCondition::FixedValue => "fixedValue",
            FieldCondition::ZeroGradient => "zeroGradient",
            FieldCondition::NoSlip => "noSlip",
            FieldCondition::Slip => "slip",
            FieldCondition::PressureInletOutletVelocity => "pressureInletOutletVelocity",
            FieldCondition::FreestreamVelocity => "freestreamVelocity",
            FieldCondition::FreestreamPressure => "freestreamPressure",
            FieldCondition::TotalPressure => "totalPressure",
            FieldCondition::MovingGround => "movingGround",
        }
    }
}

/// PHY-14: the fields whose condition type the user picks per patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryField {
    Velocity,
    Pressure,
}

impl BoundaryField {
    pub const ALL: [BoundaryField; 2] = [BoundaryField::Velocity, BoundaryField::Pressure];

    /// The field's file name in `0/`.
    pub fn file(self) -> &'static str {
        match self {
            BoundaryField::Velocity => "U",
            BoundaryField::Pressure => "p",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BoundaryField::Velocity => ui_text::tr!("case_writer.wizard_state.velocity_u"),
            BoundaryField::Pressure => ui_text::tr!("case_writer.wizard_state.pressure_p"),
        }
    }

    /// The types this field may use with `family`'s physics. PHY-10: a compressible family's
    /// `p` is the absolute static pressure, whose total-pressure condition needs the gas's
    /// ratio of specific heats, so it is not offered there.
    pub fn valid_conditions(self, family: SolverFamily) -> &'static [FieldCondition] {
        match self {
            BoundaryField::Velocity => &[
                FieldCondition::FixedValue,
                FieldCondition::ZeroGradient,
                FieldCondition::NoSlip,
                FieldCondition::Slip,
                FieldCondition::PressureInletOutletVelocity,
                FieldCondition::FreestreamVelocity,
                FieldCondition::MovingGround,
            ],
            BoundaryField::Pressure if family.is_compressible() => &[
                FieldCondition::FixedValue,
                FieldCondition::ZeroGradient,
                FieldCondition::FreestreamPressure,
            ],
            BoundaryField::Pressure => &[
                FieldCondition::FixedValue,
                FieldCondition::ZeroGradient,
                FieldCondition::TotalPressure,
                FieldCondition::FreestreamPressure,
            ],
        }
    }

    /// The type written when the user has not chosen one: what each role always wrote.
    pub fn role_default(self, role: PatchRole) -> FieldCondition {
        match (self, role) {
            (BoundaryField::Velocity, PatchRole::Inlet) => FieldCondition::FixedValue,
            (BoundaryField::Velocity, PatchRole::Outlet) => FieldCondition::ZeroGradient,
            (BoundaryField::Velocity, PatchRole::Wall) => FieldCondition::NoSlip,
            (BoundaryField::Velocity, PatchRole::Freestream) => FieldCondition::FreestreamVelocity,
            (BoundaryField::Pressure, PatchRole::Inlet | PatchRole::Wall) => {
                FieldCondition::ZeroGradient
            }
            (BoundaryField::Pressure, PatchRole::Outlet) => FieldCondition::FixedValue,
            (BoundaryField::Pressure, PatchRole::Freestream) => FieldCondition::FreestreamPressure,
        }
    }
}

impl PatchAssignment {
    /// PHY-14: the user's chosen type for `field`, if any.
    pub fn chosen_condition(&self, field: BoundaryField) -> Option<FieldCondition> {
        match field {
            BoundaryField::Velocity => self.velocity_condition,
            BoundaryField::Pressure => self.pressure_condition,
        }
    }

    pub fn chosen_condition_mut(&mut self, field: BoundaryField) -> &mut Option<FieldCondition> {
        match field {
            BoundaryField::Velocity => &mut self.velocity_condition,
            BoundaryField::Pressure => &mut self.pressure_condition,
        }
    }

    /// PHY-14: the type written for `field` on this (non-constraint, role-assigned) patch.
    pub fn condition(&self, field: BoundaryField) -> Option<FieldCondition> {
        self.chosen_condition(field)
            .or_else(|| self.role.map(|r| field.role_default(r)))
    }

    /// `Some(type)` when the mesh fixes this patch's boundary condition (`empty`, `symmetry`, …).
    pub fn constraint_type(&self) -> Option<&str> {
        self.mesh_patch_type
            .as_deref()
            .filter(|t| CONSTRAINT_PATCH_TYPES.contains(t))
    }
}

/// The RANS turbulence models the wizard offers for simpleFoam.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TurbulenceModel {
    KEpsilon,
    KOmegaSst,
    /// PHY-05: the one-equation Spalart-Allmaras model (transports `nuTilda`).
    SpalartAllmaras,
}

impl TurbulenceModel {
    pub const ALL: [TurbulenceModel; 3] = [
        TurbulenceModel::KEpsilon,
        TurbulenceModel::KOmegaSst,
        TurbulenceModel::SpalartAllmaras,
    ];

    /// The OpenFOAM model name (`RASModel` / `model` entry).
    pub fn name(&self) -> &'static str {
        match self {
            TurbulenceModel::KEpsilon => "kEpsilon",
            TurbulenceModel::KOmegaSst => "kOmegaSST",
            TurbulenceModel::SpalartAllmaras => "SpalartAllmaras",
        }
    }

    /// The turbulence fields the model transports (each gets a `0/` file, a solver, a
    /// divergence scheme, a residual target and a relaxation factor).
    pub fn transported_fields(&self) -> &'static [&'static str] {
        match self {
            TurbulenceModel::KEpsilon => &["k", "epsilon"],
            TurbulenceModel::KOmegaSst => &["k", "omega"],
            TurbulenceModel::SpalartAllmaras => &["nuTilda"],
        }
    }
}

/// PHY-05: the near-wall treatment. Wall functions bridge the viscous sublayer (first cell at
/// y+ of about 30 or more); resolving the wall integrates through it (first cell at y+ of about
/// 1, e.g. from the Mesh tab's y-plus calculator) and needs a model that is valid there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WallTreatment {
    #[default]
    WallFunctions,
    ResolveWall,
}

impl WallTreatment {
    pub const ALL: [WallTreatment; 2] = [WallTreatment::WallFunctions, WallTreatment::ResolveWall];

    pub fn label(self) -> &'static str {
        match self {
            WallTreatment::WallFunctions => {
                ui_text::tr!("case_writer.wizard_state.wall_functions_first_cell_y_30")
            }
            WallTreatment::ResolveWall => {
                ui_text::tr!("case_writer.wizard_state.resolve_the_wall_first_cell_y")
            }
        }
    }

    /// The change-history value.
    // not-ui-text-block: saved change-history value
    pub fn history_value(self) -> &'static str {
        match self {
            WallTreatment::WallFunctions => "Wall functions",
            WallTreatment::ResolveWall => "Resolve the wall",
        }
    }

    pub fn from_history_value(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.history_value() == value)
    }
}

/// PHY-05: the change-history name of the wall-treatment choice.
// not-ui-text-block: saved change-history name or value
pub const WALL_TREATMENT_FIELD: &str = "Wall treatment";

/// A small, documented, fixed set of simpleFoam-appropriate schemes — not a scheme-
/// recommendation engine computed from the mesh/flow regime (see this epic's Context).
/// TOR-03-IKDRVS2: these are what get written when the user doesn't override them.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SchemeDefaults {
    pub turbulence_model: TurbulenceModel,
    pub div_scheme: String,
    pub grad_scheme: String,
    pub laplacian_scheme: String,
}

// not-ui-text-block: OpenFOAM scheme names
impl Default for SchemeDefaults {
    fn default() -> Self {
        Self {
            turbulence_model: TurbulenceModel::KEpsilon,
            div_scheme: "Gauss upwind".to_string(),
            grad_scheme: "Gauss linear".to_string(),
            laplacian_scheme: "Gauss linear corrected".to_string(),
        }
    }
}

/// PHY-18: the discretisation-scheme presets for a solver family. A preset fills the three
/// scheme fields; the user can still edit each one afterwards (the preset then reads Custom).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SchemePreset {
    /// First-order upwind convection: converges on poor meshes, most numerical diffusion.
    /// The same schemes as `SchemeDefaults::default()`.
    Robust,
    /// Second-order `linearUpwind` convection with a limited gradient and limited non-orthogonal
    /// correction: second order on most meshes, still stable on skewed cells.
    Balanced,
    /// Second-order TVD convection (`limitedLinear 1`) with an unlimited gradient and full
    /// non-orthogonal correction: least diffusion, needs a good-quality mesh. (`linearUpwind`
    /// with an unlimited gradient diverged on OpenFOAM 11's pitzDailySteady, so it is not used.)
    Accurate,
}

impl SchemePreset {
    pub const ALL: [SchemePreset; 3] = [
        SchemePreset::Robust,
        SchemePreset::Balanced,
        SchemePreset::Accurate,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            SchemePreset::Robust => ui_text::tr!("case_writer.wizard_state.robust"),
            SchemePreset::Balanced => ui_text::tr!("case_writer.wizard_state.balanced"),
            SchemePreset::Accurate => ui_text::tr!("case_writer.wizard_state.accurate"),
        }
    }

    /// One line for the UI: what the preset trades.
    pub fn description(&self) -> &'static str {
        match self {
            SchemePreset::Robust => {
                ui_text::tr!("case_writer.wizard_state.first_order_upwind_convection_converges")
            }
            SchemePreset::Balanced => {
                ui_text::tr!("case_writer.wizard_state.second_order_convection_with_limited")
            }
            SchemePreset::Accurate => {
                ui_text::tr!("case_writer.wizard_state.second_order_tvd_convection_unlimited")
            }
        }
    }

    /// `(divergence, gradient, laplacian)` scheme text for `family`. PHY-10: the same three
    /// presets serve every family; a steady family's convection is written `bounded`.
    // not-ui-text-block: OpenFOAM scheme names
    pub fn schemes(&self, family: SolverFamily) -> (&'static str, &'static str, &'static str) {
        let _ = family;
        match self {
            SchemePreset::Robust => ("Gauss upwind", "Gauss linear", "Gauss linear corrected"),
            SchemePreset::Balanced => (
                "Gauss linearUpwind grad(U)",
                "cellLimited Gauss linear 1",
                "Gauss linear limited corrected 0.5",
            ),
            SchemePreset::Accurate => (
                "Gauss limitedLinear 1",
                "Gauss linear",
                "Gauss linear corrected",
            ),
        }
    }
}

impl SchemeDefaults {
    /// PHY-18: sets the three scheme fields to `preset`'s, keeping the turbulence model.
    pub fn apply_preset(&mut self, preset: SchemePreset, family: SolverFamily) {
        let (div, grad, laplacian) = preset.schemes(family);
        self.div_scheme = div.to_string();
        self.grad_scheme = grad.to_string();
        self.laplacian_scheme = laplacian.to_string();
    }

    /// The preset whose schemes these are (spacing and a leading `bounded` ignored), or `None`
    /// when the user edited them (Custom).
    pub fn preset(&self, family: SolverFamily) -> Option<SchemePreset> {
        let norm = |s: &str| {
            let s = s.trim();
            s.strip_prefix("bounded ")
                .unwrap_or(s)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        SchemePreset::ALL.into_iter().find(|p| {
            let (div, grad, laplacian) = p.schemes(family);
            norm(&self.div_scheme) == div
                && norm(&self.grad_scheme) == grad
                && norm(&self.laplacian_scheme) == laplacian
        })
    }
}

/// Declares [`FieldId`] with the list of every variant (VER-09: the range test walks `ALL`, so
/// a new field cannot be left out of it).
macro_rules! field_ids {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$doc:meta])* $variant:ident,)* }) => {
        $(#[$meta])*
        pub enum $name {
            $($(#[$doc])* $variant,)*
        }

        impl $name {
            /// Every field.
            pub const ALL: &[$name] = &[$($name::$variant,)*];
        }
    };
}

field_ids! {
/// The wizard's individually validated, non-patch inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldId {
    InletVelocity,
    TurbulenceIntensity,
    TurbulenceLengthScale,
    KinematicViscosity,
    /// TOR-03-M4puXO2: the force coefficients' reference length `lRef`, in the project's length
    /// unit (written in metres).
    ReferenceLength,
    /// TOR-03-M4puXO2: the force coefficients' reference area `Aref`, in the project's length
    /// unit squared (written in square metres).
    ReferenceArea,
    /// TOR-03-vR41Xtr: the moment centre's coordinates, in the project's length unit.
    MomentCentreX,
    MomentCentreY,
    MomentCentreZ,
    /// TOR-03-CalFuzr / TOR-03-Wd0rSt2: the freestream density `rhoInf`, kg/m^3.
    FreestreamDensity,
    /// TOR-03-PgMEjaV: the drag and lift directions, three numbers each (any length ≥ 1e-9;
    /// written scaled to unit length).
    DragDirection,
    LiftDirection,
    /// PRJ-09: the project's reference pressure `pRef`, Pa (blank = 0) — the pressure the
    /// force function objects subtract before integrating, so a gauge or absolute pressure
    /// field gives the same forces.
    ReferencePressure,
    DivScheme,
    GradScheme,
    LaplacianScheme,
    /// PHY-16: the angle of attack alpha, degrees (rotation of the inflow from +x towards +z).
    AngleOfAttack,
    /// PHY-16: the sideslip angle beta, degrees (rotation of the inflow from +x towards +y).
    Sideslip,
    /// PHY-07: the number of steady iterations (`controlDict` `endTime`, `deltaT 1`).
    Iterations,
    /// PHY-07: the `residualControl` targets for p, U and the turbulence fields.
    ResidualTargetP,
    ResidualTargetU,
    ResidualTargetTurbulence,
    /// PHY-07: the relaxation factors for p (field), U and the turbulence fields (equations).
    RelaxationP,
    RelaxationU,
    RelaxationTurbulence,
    /// PHY-21: the probe points, `(x, y, z)` triples separated by `;`, in the project's length
    /// unit (written in metres).
    ProbeLocations,
    /// PHY-10: a transient family's end time, time step, Courant limit and write interval.
    EndTime,
    TimeStep,
    MaxCourant,
    WriteInterval,
    /// PHY-10: a compressible family's freestream temperature (K) and pressure.
    FreestreamTemperature,
    FreestreamPressure,
    /// A buoyant family's gravity vector (m/s^2) and optional wall temperature (K); the wall
    /// temperature is also an ADV-05 isothermal wall's.
    Gravity,
    WallTemperature,
    /// ADV-05: a radiative-equilibrium wall's emissivity and surroundings temperature (K).
    WallEmissivity,
    SurroundingsTemperature,
    /// A reacting family's inlet fuel mass fraction and initial (ignition) temperature (K).
    FuelMassFraction,
    IgnitionTemperature,
    /// PHY-03: the simulated time at which an LES run starts averaging, s.
    AveragingStart,
    /// PHY-04: the cell size in the separated region and the shear-layer thickness it must
    /// resolve, in the project's length unit.
    SeparatedCellSize,
    ShearLayerThickness,
}
}

/// PHY-13: what a solver-family change would do to the case (see
/// `WizardState::family_change_preview`).
#[derive(Clone, Debug, PartialEq)]
pub struct FamilyChange {
    pub from: SolverFamily,
    pub to: SolverFamily,
    /// Settings the new family does not have, by their change-history name.
    pub removed: Vec<String>,
    /// Settings the new family adds, with the value they start at.
    pub added: Vec<(String, String)>,
    /// Settings both have whose value differs: name, old, new.
    pub changed: Vec<(String, String, String)>,
    /// `true` when the case files could be worked out for both families (the case validates).
    pub files_known: bool,
    pub files_removed: Vec<String>,
    pub files_added: Vec<String>,
}

/// What a `FieldError` is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorLocation {
    /// A boundary patch's role (TOR-03-uvQrkP0).
    Patch(String),
    Field(FieldId),
    /// TOR-03-U7VCOFp: the "Monitor forces and moments" choice itself (e.g. switched on with no
    /// Wall patch to integrate over).
    ForceMonitoring,
    /// PHY-21: the function-object choices (e.g. surface sampling with no Wall patch).
    FunctionObjects,
    /// PHY-05: the wall treatment (resolving the wall with a model that cannot).
    WallTreatment,
    /// PHY-04: the turbulence model (a DES case built on a model that has no DES form).
    TurbulenceModel,
    /// Writing the case to disk (not a form field).
    CaseDirectory,
    /// PHY-17: the initial conditions (a mapped start with no previous case chosen).
    InitialConditions,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldError {
    pub location: ErrorLocation,
    /// Names the problem and the fix (CLAUDE.md error-message standard).
    pub message: String,
}

impl FieldError {
    fn field(id: FieldId, message: String) -> Self {
        Self {
            location: ErrorLocation::Field(id),
            message,
        }
    }
}

/// The wizard's validated physical inputs, in SI units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalInputs {
    /// Inlet / freestream speed along +x (the meshing domain's chord axis), m/s.
    pub inlet_velocity_mps: f64,
    /// Turbulence intensity, percent of the inlet speed (0 < I <= 100).
    pub turbulence_intensity_percent: f64,
    /// Turbulence (mixing) length scale, m.
    pub turbulence_length_scale_m: f64,
    /// Kinematic viscosity nu, m^2/s.
    pub kinematic_viscosity_m2ps: f64,
}

/// TOR-03-IKDRVS2 declared default: kinematic viscosity of air at 20 °C and 1 atm, m^2/s —
/// 1.516e-5 rounded to 1.5e-5 (Çengel & Cimbala, *Fluid Mechanics*, Table A-9, properties of
/// air at 1 atm). Prefilled visibly in the wizard's field (hint "Default: air at 20 °C"),
/// editable, and still validated; it is what gets written as `nu`.
pub const AIR_20C_KINEMATIC_VISCOSITY_M2PS: f64 = 1.5e-5;

/// TOR-03-IKDRVS2 declared default: turbulence length scale = 0.07 × the characteristic
/// length L (here the chord: the geometry's bounding-box X-extent in metres) — the standard
/// fully-developed-flow estimate l = 0.07 L (Versteeg & Malalasekera, *An Introduction to
/// Computational Fluid Dynamics*, 2nd ed., §9.10; ANSYS Fluent User's Guide, "Estimating
/// Turbulence Length Scale"). With no chord known the field stays empty and required.
pub const LENGTH_SCALE_CHORD_FRACTION: f64 = 0.07;

/// The text a declared default is prefilled as: 5 significant digits, then shortest form.
/// PHY-22: the change-history field a raw edit of `path` is recorded under.
pub fn raw_edit_field(path: &str) -> String {
    format!("{RAW_EDIT_FIELD_PREFIX}{path})")
}

/// The start of every raw-edit history field name.
// not-ui-text-block: saved change-history name or value
pub const RAW_EDIT_FIELD_PREFIX: &str = "Raw edit (";

/// The value a raw-edit history entry records: not the file itself, which can be long.
// not-ui-text-block: saved change-history value, compared
pub fn raw_edit_summary(text: &str) -> String {
    format!("edited by hand ({} lines)", text.lines().count())
}

/// What a raw-edit history entry records once the edit is reverted.
// not-ui-text-block: saved change-history name or value
pub const RAW_EDIT_REVERTED: &str = "generated";

pub fn default_text(value: f64) -> String {
    let rounded: f64 = format!("{value:.4e}").parse().unwrap_or(value);
    rounded.to_string()
}

/// Serde default for `WizardState::force_axes_typed`: a project file without the entry predates
/// PHY-26 and keeps its typed directions.
fn typed_force_axes_for_old_projects() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WizardState {
    pub solver_family: Option<SolverFamily>,
    pub patch_roles: Vec<PatchAssignment>,
    /// Raw text as typed, m/s.
    pub inlet_velocity_text: String,
    /// Raw text as typed, %.
    pub turbulence_intensity_text: String,
    /// Raw text as typed, m.
    pub turbulence_length_scale_text: String,
    /// Raw text as typed, m^2/s.
    pub kinematic_viscosity_text: String,
    /// TOR-03-M4puXO2: raw text as typed, in the project's length unit — the force
    /// coefficients' `lRef` (required while force and moment monitoring is on; no prefill).
    /// Project files from before Epic KkBQccl hold metres here; see
    /// `reference_lengths_in_project_unit`.
    #[serde(default)]
    pub reference_length_text: String,
    /// TOR-03-M4puXO2: raw text as typed, in the project's length unit squared — `Aref`.
    #[serde(default)]
    pub reference_area_text: String,
    pub schemes: SchemeDefaults,
    /// TOR-03-U7VCOFp: "Monitor forces and moments" — off until the user switches it on. Off:
    /// none of the inputs below are required and no forces/forceCoeffs function object is
    /// written.
    #[serde(default)]
    pub force_monitoring: bool,
    /// TOR-03-vR41Xtr: the moment centre's X, Y, Z as typed, in the project's length unit.
    #[serde(default)]
    pub moment_centre_text: [String; 3],
    /// TOR-03-CalFuzr: the freestream density as typed, kg/m^3.
    #[serde(default)]
    pub freestream_density_text: String,
    /// TOR-03-PgMEjaV: the drag direction as typed — three numbers, e.g. `(1, 0, 0)`.
    #[serde(default)]
    pub drag_direction_text: String,
    /// TOR-03-PgMEjaV: the lift direction as typed — three numbers, e.g. `(0, 0, 1)`.
    #[serde(default)]
    pub lift_direction_text: String,
    /// PHY-26: "Force axes follow the inflow (alpha, beta)". `false` (the default for a new
    /// case): the drag direction, lift direction and pitch axis written into `forces` and
    /// `forceCoeffs` are the wind axes of the angle of attack and sideslip, and the typed
    /// directions are ignored. `true`: the typed directions are used. Stored inverted so that a
    /// project file from before this option (no entry) keeps writing its typed directions.
    #[serde(default = "typed_force_axes_for_old_projects")]
    pub force_axes_typed: bool,
    /// PRJ-09: the reference pressure as typed, Pa; blank means 0.
    #[serde(default)]
    pub reference_pressure_text: String,
    /// BAS-09: the unit system the velocity, turbulence length scale, viscosity, density and
    /// reference pressure texts are typed in (written to OpenFOAM in SI). Older projects are SI.
    #[serde(default)]
    pub unit_system: UnitSystem,
    /// `true` once `reference_length_text` / `reference_area_text` are in the project's length
    /// unit. Project files written before Epic KkBQccl lack it (`false`): their reference values
    /// are metres, converted once by `migrate_legacy_reference_units`.
    #[serde(default)]
    pub reference_lengths_in_project_unit: bool,
    /// PHY-07 / PHY-16: the flow direction and the steady solver controls. Project files from
    /// before these existed get `SolverControls::default()` — the values the case writer used to
    /// hard-code, so an older project writes the same case it always did.
    #[serde(default)]
    pub controls: SolverControls,
    /// PHY-22: the generated files the user edited by hand in the raw editor, keyed by their
    /// case-relative path (`system/fvSchemes`); each replaces the generated text when the case
    /// is written. Saved only after the syntax check passed.
    #[serde(default)]
    pub raw_overrides: std::collections::BTreeMap<String, String>,
    /// PHY-21: the function objects picked from the list beyond forces and force coefficients
    /// (which `force_monitoring` switches). Older project files select none.
    #[serde(default)]
    pub function_objects: FunctionObjectChoices,
    /// PHY-05: how the turbulence model treats walls. Older project files use wall functions,
    /// which is what they always wrote.
    #[serde(default)]
    pub wall_treatment: WallTreatment,
    /// PHY-01: the physics wizard's answers (physics type, time treatment, turbulence), when
    /// given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physics: Option<crate::physics::PhysicsChoice>,
    /// PHY-17: how the flow fields start. Older project files start uniform, as they always
    /// did (and a uniform start is not saved, so their files are unchanged).
    #[serde(
        default,
        skip_serializing_if = "crate::initial_conditions::InitialCondition::is_uniform"
    )]
    pub initial_condition: crate::initial_conditions::InitialCondition,
    /// PHY-17: the previous case a mapped start maps from (its folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_source: Option<std::path::PathBuf>,
    /// PHY-19: the linear solvers and tolerances. Older project files use Standard, what they
    /// always wrote (and Standard is not saved, so their files are unchanged).
    #[serde(
        default,
        skip_serializing_if = "crate::linear_solvers::LinearSolverPreset::is_standard"
    )]
    pub linear_solvers: crate::linear_solvers::LinearSolverPreset,
    /// PHY-10: a compressible family's freestream static temperature as typed, K. Not saved
    /// while empty, so files of incompressible projects are unchanged.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub freestream_temperature_text: String,
    /// PHY-10: a compressible family's freestream absolute static pressure as typed, in the
    /// unit system's pressure unit.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub freestream_pressure_text: String,
    /// A buoyant family's gravity vector `x y z` in m/s^2.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gravity_text: String,
    /// A buoyant family's wall temperature in K; blank leaves the walls adiabatic.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wall_temperature_text: String,
    /// ADV-05: a compressible family's wall thermal condition. Not saved while adiabatic.
    #[serde(
        default,
        skip_serializing_if = "crate::wall_thermal::WallThermalKind::is_adiabatic"
    )]
    pub wall_thermal: crate::wall_thermal::WallThermalKind,
    /// ADV-05: the radiative wall's emissivity as typed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wall_emissivity_text: String,
    /// ADV-05: the temperature of the radiative wall's surroundings, K, as typed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub surroundings_temperature_text: String,
    /// A reacting family's methane mass fraction in the inflow, as typed (0 to 0.3).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fuel_mass_fraction_text: String,
    /// A reacting family's starting gas temperature in K: the chemistry needs a hot domain to
    /// light the incoming mixture.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ignition_temperature_text: String,
    /// PHY-03: the large-eddy simulation inputs (SGS model, filter width, averaging start,
    /// inflow turbulence). Not saved while at their defaults, so other families' files are
    /// unchanged.
    #[serde(default, skip_serializing_if = "crate::les::LesSettings::is_default")]
    pub les: crate::les::LesSettings,
    /// PHY-04: the detached-eddy simulation inputs (variant, separated-region cell size,
    /// shear-layer thickness). Not saved while at their defaults.
    #[serde(default, skip_serializing_if = "crate::les::DesSettings::is_default")]
    pub des: crate::les::DesSettings,
    /// ADV-34: the user's own chemistry for a reacting family, imported from OpenFOAM
    /// `reactions` and thermo files; `None` uses the built-in one-step methane chemistry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_chemistry: Option<crate::chemistry_import::ImportedChemistry>,
}

/// A reacting family's validated mixture inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactingInputs {
    /// Methane mass fraction of the inflow (the rest is air: 23.3 percent oxygen, the rest
    /// nitrogen).
    pub fuel_mass_fraction: f64,
    /// The temperature of the gas in the domain at the start, K.
    pub ignition_temperature_k: f64,
}

/// A buoyant family's validated gravity and wall temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuoyancyInputs {
    pub gravity_m_s2: [f64; 3],
    /// `None`: the walls are adiabatic.
    pub wall_temperature_k: Option<f64>,
}

/// PHY-21: the optional function objects, each off until the user picks it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FunctionObjectChoices {
    /// p and U at the probe points, every iteration.
    pub probes: bool,
    /// The probe points as typed (`FieldId::ProbeLocations`).
    pub probe_locations_text: String,
    /// The solved fields' initial residuals, every iteration.
    pub residuals: bool,
    /// The running mean of U and p.
    pub field_average: bool,
    /// p and U on the Wall patches, as VTK surfaces, at every write time.
    pub surface_sampling: bool,
    /// MON-07: the minimum and maximum of p, U and the turbulence fields, every iteration.
    pub field_min_max: bool,
    /// MON-06: the area-averaged p and U on each Inlet and Outlet patch, every iteration.
    pub surface_averages: bool,
}

/// PHY-21: the change-history names of the function-object choices, with how each is read
/// and set.
// not-ui-text-block: change-history field names, saved and matched
pub const FUNCTION_OBJECT_FIELDS: [&str; 6] = [
    "Function object: probes",
    "Function object: residuals",
    "Function object: field averaging",
    "Function object: surface sampling",
    "Function object: field minimum and maximum",
    "Function object: surface averages",
];

impl FunctionObjectChoices {
    fn flag_mut(&mut self, index: usize) -> &mut bool {
        match index {
            0 => &mut self.probes,
            1 => &mut self.residuals,
            2 => &mut self.field_average,
            3 => &mut self.surface_sampling,
            4 => &mut self.field_min_max,
            _ => &mut self.surface_averages,
        }
    }

    fn flag(&self, index: usize) -> bool {
        match index {
            0 => self.probes,
            1 => self.residuals,
            2 => self.field_average,
            3 => self.surface_sampling,
            4 => self.field_min_max,
            _ => self.surface_averages,
        }
    }
}

/// PHY-06: the time scheme of a transient family (`ddtSchemes default`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimeScheme {
    /// First-order implicit Euler: bounded, the most numerical damping of time-resolved features.
    #[default]
    Euler,
    /// Second-order backward differencing: more accurate, stable at moderate Courant numbers.
    Backward,
    /// Second-order Crank-Nicolson with a blending of 0.9 (1 is pure Crank-Nicolson, 0 Euler):
    /// least damping, needs a small Courant number.
    CrankNicolson,
}

impl TimeScheme {
    pub const ALL: [TimeScheme; 3] = [
        TimeScheme::Euler,
        TimeScheme::Backward,
        TimeScheme::CrankNicolson,
    ];

    // not-ui-text-block: time scheme, saved in history and parsed back
    pub fn label(self) -> &'static str {
        match self {
            TimeScheme::Euler => "Euler (first order)",
            TimeScheme::Backward => "Backward (second order)",
            TimeScheme::CrankNicolson => "Crank-Nicolson 0.9 (second order)",
        }
    }

    /// The `ddtSchemes default` entry.
    // not-ui-text-block: OpenFOAM keyword
    pub fn foam(self) -> &'static str {
        match self {
            TimeScheme::Euler => "Euler",
            TimeScheme::Backward => "backward",
            TimeScheme::CrankNicolson => "CrankNicolson 0.9",
        }
    }

    /// The change-history text (the label).
    pub fn from_history_value(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.label() == value)
    }
}

/// PHY-07 / PHY-16: the flow angles and the steady pressure-velocity controls, as typed. Each is
/// a declared default, prefilled visibly in the wizard, editable, and still validated.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SolverControls {
    /// Degrees.
    pub angle_of_attack_text: String,
    /// Degrees.
    pub sideslip_text: String,
    pub iterations_text: String,
    pub residual_p_text: String,
    pub residual_u_text: String,
    pub residual_turbulence_text: String,
    pub relaxation_p_text: String,
    pub relaxation_u_text: String,
    pub relaxation_turbulence_text: String,
    /// PHY-07: use the SIMPLEC (`consistent yes;`) pressure-velocity coupling.
    pub simplec: bool,
    /// PHY-10: a transient family's end time, s (`controlDict` `endTime`).
    pub end_time_text: String,
    /// PHY-10: a transient family's (first) time step, s (`deltaT`).
    pub time_step_text: String,
    /// PHY-10: the largest Courant number the adjustable time step allows (`maxCo`).
    pub max_courant_text: String,
    /// PHY-10: the simulated time between written results, s (`writeInterval`).
    pub write_interval_text: String,
    /// PHY-10: let the solver adjust the time step to keep the Courant number at `maxCo`
    /// (`adjustTimeStep yes`). Off: every step is `deltaT`.
    pub adjust_time_step: bool,
    /// PHY-06: the time scheme of a transient family (`ddtSchemes`).
    pub time_scheme: TimeScheme,
}

impl Default for SolverControls {
    fn default() -> Self {
        Self {
            angle_of_attack_text: "0".into(),
            sideslip_text: "0".into(),
            iterations_text: "1000".into(),
            residual_p_text: "1e-4".into(),
            residual_u_text: "1e-5".into(),
            residual_turbulence_text: "1e-5".into(),
            relaxation_p_text: "0.3".into(),
            relaxation_u_text: "0.7".into(),
            relaxation_turbulence_text: "0.7".into(),
            simplec: false,
            end_time_text: "1".into(),
            time_step_text: "1e-4".into(),
            max_courant_text: "1".into(),
            write_interval_text: "0.01".into(),
            adjust_time_step: true,
            time_scheme: TimeScheme::Euler,
        }
    }
}

/// PHY-10: a transient family's validated time controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransientSettings {
    pub end_time_s: f64,
    pub time_step_s: f64,
    pub max_courant: f64,
    pub write_interval_s: f64,
    pub adjust_time_step: bool,
}

/// PHY-10: a compressible family's validated freestream state (perfect gas, air).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThermoInputs {
    /// Freestream static temperature, K.
    pub temperature_k: f64,
    /// Freestream absolute static pressure, Pa.
    pub pressure_pa: f64,
}

/// PHY-10: air as a perfect gas with constant properties (the OpenFOAM tutorials' air:
/// molar mass 28.96586 kg/kmol (ADV-03's shared air value), Cp 1005 J/(kg K), Prandtl
/// number 0.71).
pub const AIR_MOLAR_MASS: f64 = crate::gas_properties::AIR_MOL_WEIGHT;
pub const AIR_CP: f64 = 1005.0;
pub const AIR_PRANDTL: f64 = 0.71;
/// The universal gas constant, J/(kmol K) (OpenFOAM's `RR`).
pub const UNIVERSAL_GAS_CONSTANT: f64 = 8314.47;

impl ThermoInputs {
    /// The freestream density of the perfect gas, `p / (R T)`, kg/m^3.
    pub fn density(&self) -> f64 {
        self.pressure_pa / (UNIVERSAL_GAS_CONSTANT / AIR_MOLAR_MASS * self.temperature_k)
    }

    /// The speed of sound, `sqrt(gamma R T)` with `gamma = Cp / (Cp - R)`, m/s.
    pub fn speed_of_sound(&self) -> f64 {
        let r = UNIVERSAL_GAS_CONSTANT / AIR_MOLAR_MASS;
        let gamma = AIR_CP / (AIR_CP - r);
        (gamma * r * self.temperature_k).sqrt()
    }
}

/// ADV-13: a compressible family set up below Mach 0.3.
#[derive(Clone, Debug, PartialEq)]
pub struct LowMachWarning {
    pub mach: f64,
    /// The incompressible family offered instead.
    pub offer: SolverFamily,
    /// The warning, naming the Mach number and the offered solver.
    pub message: String,
}

/// ADV-15: the angle of attack at and above which a steady solve gets the separated-flow
/// warning. Most airfoils stall between 12 and 18 degrees at flight Reynolds numbers (NACA 0012
/// near 16 degrees at Re 6e6, Abbott and von Doenhoff, *Theory of Wing Sections*); 12 degrees
/// warns early.
pub const STALL_WARNING_ANGLE_DEG: f64 = 12.0;

/// ADV-15: a steady family at a high angle of attack.
#[derive(Clone, Debug, PartialEq)]
pub struct SeparatedFlowWarning {
    /// The time-accurate family offered instead.
    pub offer: SolverFamily,
    pub message: String,
}

/// ADV-13: the low-Mach guidance shown with the warning. OpenFOAM's pressure-based compressible
/// solvers need no preconditioning at low Mach; its density-based one has none.
pub const LOW_MACH_GUIDANCE: ui_text::Text =
    ui_text::text!("case_writer.wizard_state.low_mach_guidance");

/// PHY-10 declared defaults: the ISA sea-level freestream (288.15 K, 101325 Pa).
pub const ISA_SEA_LEVEL_TEMPERATURE_TEXT: &str = "288.15";
pub const ISA_SEA_LEVEL_PRESSURE_TEXT: &str = "101325";

/// PHY-07 / PHY-16: the validated flow direction and steady solver controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverSettings {
    pub angle_of_attack_deg: f64,
    pub sideslip_deg: f64,
    pub iterations: u64,
    pub residual_p: f64,
    pub residual_u: f64,
    pub residual_turbulence: f64,
    pub relaxation_p: f64,
    pub relaxation_u: f64,
    pub relaxation_turbulence: f64,
    pub simplec: bool,
}

/// PHY-16: the unit inflow direction for angle of attack `alpha` and sideslip `beta` (degrees),
/// in the meshing domain's axes (x downstream along the chord, y span, z up):
/// `(cos α cos β, sin β, sin α cos β)`. α rotates the flow from +x towards +z (positive α gives
/// a positive lift component along +z); β rotates it from +x towards +y. The vector is unit
/// length for every α and β.
pub fn flow_direction(alpha_deg: f64, beta_deg: f64) -> [f64; 3] {
    let (a, b) = (alpha_deg.to_radians(), beta_deg.to_radians());
    [a.cos() * b.cos(), b.sin(), a.sin() * b.cos()]
}

/// PHY-26: the wind axes for angle of attack `alpha` and sideslip `beta` (degrees) as
/// `(drag, lift, pitch)` unit vectors: drag along the inflow (`flow_direction`), lift
/// `(-sin α, 0, cos α)` (perpendicular to the inflow, in the x-z plane), pitch the unit vector
/// along lift × drag (+y at α = β = 0).
pub fn wind_axes(alpha_deg: f64, beta_deg: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let drag = flow_direction(alpha_deg, beta_deg);
    let a = alpha_deg.to_radians();
    let lift = [-a.sin(), 0.0, a.cos()];
    let pitch = unit_vector(cross(lift, drag));
    // `+ 0.0` turns a negative zero into 0, so the dictionaries never print "-0".
    let clean = |v: [f64; 3]| v.map(|c| c + 0.0);
    (clean(drag), clean(lift), clean(pitch))
}

/// The largest angle of attack or sideslip the wizard accepts, degrees (exclusive).
pub const MAX_FLOW_ANGLE_DEG: f64 = 90.0;
/// The most steady iterations the wizard accepts.
pub const MAX_ITERATIONS: u64 = 10_000_000;

/// PHY-10: the largest Courant number a transient family accepts. PIMPLE stays stable above 1
/// with outer correctors, but beyond this the time accuracy is gone.
pub const MAX_COURANT: f64 = 50.0;

/// TOR-03-hwXMIep: a drag or lift direction shorter than this cannot define a coefficient.
pub const MIN_DIRECTION_LENGTH: f64 = 1e-9;
/// TOR-03-96e74mF: lift and drag count as perpendicular when the dot product of their unit
/// vectors is at most this in magnitude.
pub const PERPENDICULAR_TOLERANCE: f64 = 1e-6;

/// TOR-03-vR41Xtr / TOR-03-M4puXO2 / TOR-03-CalFuzr / TOR-03-PgMEjaV: the validated force and
/// moment references, in SI — what the `forces` and `forceCoeffs` function objects are written
/// with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceReferences {
    /// The moment centre (`CofR`), m.
    pub moment_centre_m: [f64; 3],
    /// Freestream density (`rhoInf`), kg/m^3.
    pub rho_inf: f64,
    /// Reference length (`lRef`), m.
    pub l_ref_m: f64,
    /// Reference area (`Aref`), m^2.
    pub a_ref_m2: f64,
    /// Unit drag direction (`dragDir`).
    pub drag_dir: [f64; 3],
    /// Unit lift direction (`liftDir`).
    pub lift_dir: [f64; 3],
    /// PRJ-09: reference pressure (`pRef`), Pa.
    pub p_ref_pa: f64,
    /// Unit pitch axis, lift × drag (`pitchAxis`) — the axis OpenFOAM v2406 derives from
    /// `liftDir` and `dragDir` itself, written explicitly so OpenFOAM 11 uses the same one.
    pub pitch_axis: [f64; 3],
}

/// `a × b`.
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a · b`.
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled to unit length (the caller has checked `|a| >= MIN_DIRECTION_LENGTH`).
pub fn unit_vector(a: [f64; 3]) -> [f64; 3] {
    let n = norm(a);
    [a[0] / n, a[1] / n, a[2] / n]
}

/// Three numbers as the user typed a direction: `x, y, z`, `(x, y, z)`, or `(x y z)`. `None`
/// unless exactly three finite numbers are given.
pub fn parse_vector(text: &str) -> Option<[f64; 3]> {
    let inner = text.trim();
    let inner = inner
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(inner);
    let parts: Vec<&str> = inner
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 3 {
        return None;
    }
    let mut v = [0.0; 3];
    for (slot, part) in v.iter_mut().zip(&parts) {
        *slot = part.parse::<f64>().ok().filter(|x| x.is_finite())?;
    }
    Some(v)
}

/// `value` as text with up to 12 significant digits, shortest form — how a converted value is
/// shown back in a field (e.g. 0.3 m → `300` mm) without a float artefact or a lost digit.
pub fn significant_text(value: f64) -> String {
    let rounded: f64 = format!("{value:.11e}").parse().unwrap_or(value);
    rounded.to_string()
}

/// Parses one strictly positive, finite physical value, naming the problem and the fix on
/// failure. `max` is an inclusive upper bound where the quantity has one.
/// PHY-16: an angle in degrees strictly between -90 and 90.
fn parse_angle(text: &str, id: FieldId, name: &str) -> Result<f64, FieldError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_required_enter_a_value_in",
                name = name
            ),
        ));
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() && v.abs() < MAX_FLOW_ANGLE_DEG => Ok(v),
        Ok(v) if v.is_finite() => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_between_and_degrees_enter",
                name = name,
                MAX_FLOW_ANGLE_DEG = MAX_FLOW_ANGLE_DEG
            ),
        )),
        _ => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_a_number_enter_a",
                name = name
            ),
        )),
    }
}

/// PHY-07: a whole number of iterations, 1 to `MAX_ITERATIONS`.
fn parse_iterations(text: &str) -> Result<u64, FieldError> {
    let id = FieldId::Iterations;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!("case_writer.wizard_state.number_of_iterations_is_required_enter")
                .to_string(),
        ));
    }
    match trimmed.parse::<u64>() {
        Ok(n) if (1..=MAX_ITERATIONS).contains(&n) => Ok(n),
        _ => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.number_of_iterations_must_be_a",
                MAX_ITERATIONS = MAX_ITERATIONS
            ),
        )),
    }
}

/// PHY-07: a value in the open-closed range (0, `max`]: residual targets use `max` < 1 (a target
/// of 1 or more stops the run at once), relaxation factors use `max` = 1.
fn parse_fraction(
    text: &str,
    id: FieldId,
    name: &str,
    example: &str,
    max: f64,
    max_inclusive: bool,
) -> Result<f64, FieldError> {
    let trimmed = text.trim();
    let value = match trimmed.parse::<f64>() {
        _ if trimmed.is_empty() => {
            return Err(FieldError::field(
                id,
                ui_text::tr!(
                    "case_writer.wizard_state.is_required_enter_a_value_such",
                    name = name,
                    example = example
                ),
            ))
        }
        Ok(v) if v.is_finite() && v > 0.0 => v,
        Ok(v) if v.is_finite() => {
            return Err(FieldError::field(
                id,
                ui_text::tr!(
                    "case_writer.wizard_state.must_be_greater_than_0_enter",
                    name = name,
                    example = example
                ),
            ))
        }
        _ => {
            return Err(FieldError::field(
                id,
                ui_text::tr!(
                    "case_writer.wizard_state.must_be_a_number_enter_a_2",
                    name = name,
                    example = example
                ),
            ))
        }
    };
    let too_big = if max_inclusive {
        value > max
    } else {
        value >= max
    };
    if too_big {
        let bound = if max_inclusive {
            ui_text::tr!("case_writer.wizard_state.at_most")
        } else {
            ui_text::tr!("case_writer.wizard_state.less_than")
        };
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_enter_a_value_such",
                name = name,
                bound = bound,
                max = max,
                example = example
            ),
        ));
    }
    Ok(value)
}

fn parse_positive(
    text: &str,
    id: FieldId,
    name: &str,
    unit: &str,
    example: &str,
    max: Option<f64>,
) -> Result<f64, FieldError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_required_enter_a_value_in_2",
                name = name,
                unit = unit
            ),
        ));
    }
    let value = match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => v,
        _ => {
            return Err(FieldError::field(
                id,
                ui_text::tr!(
                    "case_writer.wizard_state.must_be_a_number_enter_a_3",
                    name = name,
                    unit = unit,
                    example = example
                ),
            ))
        }
    };
    if value <= 0.0 {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_greater_than_0_enter_2",
                name = name,
                unit = unit,
                example = example
            ),
        ));
    }
    if let Some(max) = max {
        if value > max {
            return Err(FieldError::field(
                id,
                ui_text::tr!(
                    "case_writer.wizard_state.must_be_at_most_enter_a",
                    name = name,
                    max = max,
                    unit = unit,
                    example = example
                ),
            ));
        }
    }
    Ok(value)
}

/// TOR-03-N4s1gMg: one coordinate of any sign (a moment centre may sit on either side of the
/// origin) — required, finite, in `unit`.
fn parse_signed(text: &str, id: FieldId, name: &str, unit: &str) -> Result<f64, FieldError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_required_enter_a_value_in_2",
                name = name,
                unit = unit
            ),
        ));
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_a_number_enter_a_4",
                name = name,
                unit = unit
            ),
        )),
    }
}

/// PRJ-09: the reference pressure — optional (blank is 0 Pa), any finite number (a gauge
/// reference can be negative).
fn parse_reference_pressure(text: &str, system: UnitSystem) -> Result<f64, FieldError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(0.0);
    }
    let q = Quantity::Pressure;
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(system.to_si(q, v)),
        _ => Err(FieldError::field(
            FieldId::ReferencePressure,
            ui_text::tr!(
                "case_writer.wizard_state.reference_pressure_must_be_a_number",
                q = system.unit(q),
                q2 = example_in(system, q, 101_325.0)
            ),
        )),
    }
}

/// BAS-09: an example value for an error message, converted from `si` into `system`.
fn example_in(system: UnitSystem, q: Quantity, si: f64) -> String {
    default_text(system.from_si(q, si))
}

/// PHY-21: the probe points — required while probes are selected: one or more `(x, y, z)`
/// triples separated by `;`, in the project's length unit; returned in metres.
fn parse_probe_locations(
    text: &str,
    unit: Option<LengthUnit>,
) -> Result<Vec<[f64; 3]>, FieldError> {
    let id = FieldId::ProbeLocations;
    let example = "(0.5, 0, 0); (1, 0, 0.1)";
    let Some(unit) = unit else {
        return Err(FieldError::field(
            id,
            ui_text::tr!("case_writer.wizard_state.the_project_has_no_length_unit").to_string(),
        ));
    };
    let u = unit.label();
    let parts: Vec<&str> = text
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.probe_locations_are_required_while_probes",
                u = u,
                example = example
            ),
        ));
    }
    parts
        .iter()
        .map(|part| {
            parse_vector(part)
                .map(|v| v.map(|c| unit.to_metres(c)))
                .ok_or_else(|| {
                    FieldError::field(
                        id,
                        ui_text::tr!(
                            "case_writer.wizard_state.probe_location_is_not_three_numbers",
                            part = part,
                            u = u,
                            example = example
                        ),
                    )
                })
        })
        .collect()
}

/// TOR-03-Wd0rSt2: the freestream density — required, a number, and greater than zero.
fn parse_density(text: &str, system: UnitSystem) -> Result<f64, FieldError> {
    let id = FieldId::FreestreamDensity;
    let q = Quantity::Density;
    let unit = system.unit(q);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.freestream_density_is_required_enter_a",
                unit = unit
            ),
        ));
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => Ok(system.to_si(q, v)),
        Ok(v) if v.is_finite() => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.freestream_density_must_be_greater_than",
                unit = unit
            ),
        )),
        _ => Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.freestream_density_must_be_a_number",
                unit = unit,
                q = example_in(system, q, 1.225)
            ),
        )),
    }
}

/// TOR-03-hwXMIep / TOR-03-PgMEjaV: a direction as three numbers, returned scaled to unit
/// length; refused (with `zero_message`) when shorter than `MIN_DIRECTION_LENGTH`.
fn parse_direction(
    text: &str,
    id: FieldId,
    name: &str,
    example: &str,
    zero_message: &str,
) -> Result<[f64; 3], FieldError> {
    if text.trim().is_empty() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_required_enter_three_numbers_x",
                name = name,
                example = example
            ),
        ));
    }
    let v = parse_vector(text).ok_or_else(|| {
        FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.must_be_three_numbers_x_y",
                name = name,
                example = example
            ),
        )
    })?;
    let length = norm(v);
    // Components near f64::MAX overflow the length to infinity, and scaling by it would give
    // (0, 0, 0) — refused, never silently turned into a zero direction.
    if !length.is_finite() {
        return Err(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_too_large_to_scale_to",
                name = name,
                example = example
            ),
        ));
    }
    if length < MIN_DIRECTION_LENGTH {
        return Err(FieldError::field(id, zero_message.to_string()));
    }
    Ok(unit_vector(v))
}

/// A scheme entry is written verbatim into `fvSchemes`, so it must be non-empty and contain no
/// dictionary syntax (`;`, `{`, `}`, quotes, newlines).
fn scheme_error(text: &str, id: FieldId, name: &str, example: &str) -> Option<FieldError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.is_required_enter_a_scheme_such",
                name = name,
                example = example
            ),
        ));
    }
    let allowed = |c: char| c.is_ascii_alphanumeric() || " ._-(),".contains(c);
    if !trimmed.chars().all(allowed) {
        return Some(FieldError::field(
            id,
            ui_text::tr!(
                "case_writer.wizard_state.contains_characters_openfoam_cannot_read",
                name = name,
                example = example
            ),
        ));
    }
    None
}

impl WizardState {
    /// The prefilled kinematic-viscosity text (`AIR_20C_KINEMATIC_VISCOSITY_M2PS`).
    pub fn kinematic_viscosity_default_text() -> String {
        default_text(AIR_20C_KINEMATIC_VISCOSITY_M2PS)
    }

    /// The prefilled length-scale text, `0.07 × chord_m`; `None` with no usable chord.
    pub fn length_scale_default_text(chord_m: Option<f64>) -> Option<String> {
        chord_m
            .filter(|c| c.is_finite() && *c > 0.0)
            .map(|c| default_text(LENGTH_SCALE_CHORD_FRACTION * c))
    }

    /// BAS-09: the declared viscosity default in the project's unit system.
    pub fn kinematic_viscosity_default_text_shown(&self) -> String {
        self.default_shown(
            Quantity::KinematicViscosity,
            Self::kinematic_viscosity_default_text(),
        )
    }

    /// BAS-09: the declared length-scale default in the project's unit system.
    pub fn length_scale_default_text_shown(&self, chord_m: Option<f64>) -> Option<String> {
        Self::length_scale_default_text(chord_m).map(|t| self.default_shown(Quantity::Length, t))
    }

    fn default_shown(&self, q: Quantity, si_text: String) -> String {
        match self.unit_system {
            UnitSystem::Si => si_text,
            sys => si_text
                .parse::<f64>()
                .map(|v| default_text(sys.from_si(q, v)))
                .unwrap_or(si_text),
        }
    }

    /// BAS-09: the fields whose unit follows the project's unit system.
    pub const UNIT_SYSTEM_FIELDS: [(FieldId, Quantity); 8] = [
        (FieldId::InletVelocity, Quantity::Velocity),
        (FieldId::TurbulenceLengthScale, Quantity::Length),
        (FieldId::KinematicViscosity, Quantity::KinematicViscosity),
        (FieldId::FreestreamDensity, Quantity::Density),
        (FieldId::ReferencePressure, Quantity::Pressure),
        (FieldId::FreestreamPressure, Quantity::Pressure),
        (FieldId::SeparatedCellSize, Quantity::Length),
        (FieldId::ShearLayerThickness, Quantity::Length),
    ];

    /// BAS-09: switches the project's unit system, converting every typed value of
    /// `UNIT_SYSTEM_FIELDS` into the new system (text that is not a number is left as typed).
    pub fn set_unit_system(&mut self, system: UnitSystem) {
        let from = self.unit_system;
        if from == system {
            return;
        }
        for (id, q) in Self::UNIT_SYSTEM_FIELDS {
            let text = self.field_text_mut(id);
            if let Some(converted) = system.convert_text(q, text, from) {
                *text = converted;
            }
        }
        self.unit_system = system;
    }

    /// BAS-09: the unit a field is typed in, for its label; `None` for unitless fields and
    /// fields in the project's length unit.
    pub fn unit_of(&self, id: FieldId) -> Option<&'static str> {
        Self::UNIT_SYSTEM_FIELDS
            .iter()
            .find(|(f, _)| *f == id)
            .map(|(_, q)| self.unit_system.unit(*q))
    }

    /// PHY-03: what an LES case starts with: a Courant target of 1 or less and a second-order
    /// time scheme (first-order Euler damps the resolved eddies). The averaging start time has
    /// no default: the user chooses it.
    fn apply_les_defaults(&mut self) {
        if !self.family().is_scale_resolving() {
            return;
        }
        let courant_ok = self
            .controls
            .max_courant_text
            .trim()
            .parse::<f64>()
            .is_ok_and(|c| c > 0.0 && c <= crate::les::LES_MAX_COURANT);
        if !courant_ok {
            self.controls.max_courant_text = LES_DEFAULT_MAX_COURANT_TEXT.to_string();
        }
        if self.controls.time_scheme == TimeScheme::Euler {
            self.controls.time_scheme = TimeScheme::Backward;
        }
    }

    /// TOR-03-IKDRVS2: prefills the declared, visible defaults for viscosity and (when the
    /// chord is known) the turbulence length scale. Never inlet velocity or intensity, and
    /// never a force or moment reference (TOR-03-N4s1gMg: those are shown empty).
    pub fn prefill_declared_defaults(&mut self, chord_m: Option<f64>) {
        self.kinematic_viscosity_text = self.kinematic_viscosity_default_text_shown();
        self.turbulence_length_scale_text = self
            .length_scale_default_text_shown(chord_m)
            .unwrap_or_default();
        self.reference_lengths_in_project_unit = true;
        self.apply_les_defaults();
        // PHY-10: a compressible family starts from the ISA sea-level freestream.
        if self.family().uses_gravity() {
            self.gravity_text = DEFAULT_GRAVITY_TEXT.to_string();
        }
        if self.family().is_reacting() {
            self.fuel_mass_fraction_text = DEFAULT_FUEL_MASS_FRACTION_TEXT.to_string();
            self.ignition_temperature_text = DEFAULT_IGNITION_TEMPERATURE_TEXT.to_string();
        }
        if self.family().is_compressible() {
            self.freestream_temperature_text = ISA_SEA_LEVEL_TEMPERATURE_TEXT.to_string();
            self.freestream_pressure_text =
                significant_text(self.unit_system.from_si(Quantity::Pressure, 101_325.0));
        }
    }

    /// Project files written before Epic KkBQccl kept `lRef`/`Aref` in metres. Converts those
    /// metre values once into `unit` (through the project's one conversion table), so they are
    /// right if the user switches monitoring on. Monitoring itself stays off (TOR-03-U7VCOFp:
    /// off until the user switches it on — an old project is not switched on for them). A no-op
    /// once `reference_lengths_in_project_unit` is set.
    pub fn migrate_legacy_reference_units(&mut self, unit: LengthUnit) {
        if self.reference_lengths_in_project_unit {
            return;
        }
        let convert = |text: &str, power: i32| -> String {
            match text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() => significant_text(v / unit.metres_per_unit().powi(power)),
                _ => text.to_string(),
            }
        };
        self.reference_length_text = convert(&self.reference_length_text, 1);
        self.reference_area_text = convert(&self.reference_area_text, 2);
        self.reference_lengths_in_project_unit = true;
    }

    /// Seeds one `PatchAssignment` (role unset) per boundary patch of the mesh.
    pub fn seed_patch_roles(&mut self, patches: &[MeshPatch]) {
        self.patch_roles = patches
            .iter()
            .map(|p| PatchAssignment {
                patch_name: p.name.clone(),
                mesh_patch_type: p.patch_type.clone(),
                role: None,
                velocity_condition: None,
                pressure_condition: None,
            })
            .collect();
    }

    /// TOR-03-uvQrkP0: the Patch Roles step's errors, in row order — an unassigned role (named
    /// patch + named field), a Wall role on a non-wall mesh patch (wall functions need a wall
    /// patch), or a patch name that is not a valid OpenFOAM word.
    pub fn patch_role_errors(&self) -> Vec<FieldError> {
        let mut errors = Vec::new();
        for p in &self.patch_roles {
            let location = ErrorLocation::Patch(p.patch_name.clone());
            if !is_valid_openfoam_word(&p.patch_name) {
                errors.push(FieldError {
                    location,
                    message: ui_text::tr!(
                        "case_writer.wizard_state.patch_is_not_a_valid_openfoam",
                        patch_name = p.patch_name
                    ),
                });
                continue;
            }
            if p.constraint_type().is_some() {
                continue;
            }
            match (p.role, p.mesh_patch_type.as_deref()) {
                (None, _) => errors.push(FieldError {
                    location,
                    message: ui_text::tr!(
                        "case_writer.wizard_state.patch_is_missing_a_required_field",
                        patch_name = p.patch_name
                    ),
                }),
                (Some(PatchRole::Wall), Some(t)) if t != "wall" => errors.push(FieldError {
                    location,
                    message: ui_text::tr!(
                        "case_writer.wizard_state.patch_is_a_patch_in_the",
                        patch_name = p.patch_name,
                        t = t
                    ),
                }),
                _ => {}
            }
            // ADV-16: the moving ground is a wall condition.
            if p.velocity_condition == Some(FieldCondition::MovingGround)
                && p.role != Some(PatchRole::Wall)
            {
                errors.push(FieldError {
                    location: ErrorLocation::Patch(p.patch_name.clone()),
                    message: ui_text::tr!(
                        "case_writer.wizard_state.patch_uses_movingground_which_is_for",
                        patch_name = p.patch_name
                    ),
                });
            }
            // PHY-14: a loaded project can still name a type the field may not use.
            let family = self
                .solver_family
                .unwrap_or(SolverFamily::SteadyIncompressibleRans);
            for field in BoundaryField::ALL {
                if let Some(chosen) = p.chosen_condition(field) {
                    if !field.valid_conditions(family).contains(&chosen) {
                        errors.push(FieldError {
                            location: ErrorLocation::Patch(p.patch_name.clone()),
                            message: ui_text::tr!(
                                "case_writer.wizard_state.patch_uses_for_which_is_not",
                                patch_name = p.patch_name,
                                keyword = chosen.keyword(),
                                label = field.label(),
                                file = field.file()
                            ),
                        });
                    }
                }
            }
        }
        errors
    }

    /// TOR-03-tJKl1WO / TOR-03-N4s1gMg: the Boundary Conditions step's errors, in on-screen
    /// field order — the physical inputs, then (with force and moment monitoring on) the force
    /// and moment references. `unit` is the project's length unit.
    pub fn boundary_condition_errors(&self, unit: Option<LengthUnit>) -> Vec<FieldError> {
        let mut errors = self.physical_inputs().err().unwrap_or_default();
        errors.extend(self.flow_angle_errors());
        errors.extend(self.force_references(unit).err().unwrap_or_default());
        errors.extend(self.function_objects_config(unit).err().unwrap_or_default());
        errors.extend(self.wall_treatment_error());
        errors.extend(self.thermo_inputs().err().unwrap_or_default());
        errors.extend(self.buoyancy_inputs().err().unwrap_or_default());
        errors.extend(self.wall_thermal_inputs().err().unwrap_or_default());
        errors.extend(self.moving_ground_error());
        errors.extend(self.reacting_inputs().err().unwrap_or_default());
        errors
    }

    /// A reacting family's validated fuel mass fraction (above 0, at most 0.3: the methane/air
    /// flammable range is about 0.03 to 0.15) and starting gas temperature in K (at most 3500);
    /// `Ok(None)` for any other family.
    pub fn reacting_inputs(&self) -> Result<Option<ReactingInputs>, Vec<FieldError>> {
        if !self.family().is_reacting() {
            return Ok(None);
        }
        let fuel = parse_positive(
            &self.fuel_mass_fraction_text,
            FieldId::FuelMassFraction,
            ui_text::tr!("case_writer.wizard_state.fuel_mass_fraction"),
            ui_text::tr!("case_writer.wizard_state.no_unit"),
            DEFAULT_FUEL_MASS_FRACTION_TEXT,
            Some(MAX_FUEL_MASS_FRACTION),
        );
        let ignition = parse_positive(
            &self.ignition_temperature_text,
            FieldId::IgnitionTemperature,
            ui_text::tr!("case_writer.wizard_state.ignition_temperature"),
            "K",
            DEFAULT_IGNITION_TEMPERATURE_TEXT,
            Some(MAX_IGNITION_TEMPERATURE),
        );
        match (fuel, ignition) {
            (Ok(fuel_mass_fraction), Ok(ignition_temperature_k)) => Ok(Some(ReactingInputs {
                fuel_mass_fraction,
                ignition_temperature_k,
            })),
            (f, i) => Err([f.err(), i.err()].into_iter().flatten().collect()),
        }
    }

    /// A buoyant family's validated gravity vector (m/s^2, not zero: no gravity is no
    /// buoyancy, and a `p_rgh` case with none is the wrong solver) and wall temperature in K
    /// (`None` when blank: adiabatic walls); `Ok(None)` for any other family.
    pub fn buoyancy_inputs(&self) -> Result<Option<BuoyancyInputs>, Vec<FieldError>> {
        if !self.family().uses_gravity() {
            return Ok(None);
        }
        let gravity = match parse_vector(&self.gravity_text) {
            Some(g) if g.iter().any(|c| *c != 0.0) => Ok(g),
            _ => Err(FieldError::field(
                FieldId::Gravity,
                ui_text::tr!(
                    "case_writer.wizard_state.gravity_must_be_three_numbers_x",
                    DEFAULT_GRAVITY_TEXT = DEFAULT_GRAVITY_TEXT
                ),
            )),
        };
        let wall = if self.wall_temperature_text.trim().is_empty() || !self.family().is_buoyant() {
            Ok(None)
        } else {
            parse_positive(
                &self.wall_temperature_text,
                FieldId::WallTemperature,
                ui_text::tr!("case_writer.wizard_state.wall_temperature"),
                "K",
                "310",
                None,
            )
            .map(Some)
        };
        match (gravity, wall) {
            (Ok(gravity_m_s2), Ok(wall_temperature_k)) => Ok(Some(BuoyancyInputs {
                gravity_m_s2,
                wall_temperature_k,
            })),
            (g, w) => Err([g.err(), w.err()].into_iter().flatten().collect()),
        }
    }

    /// ADV-05: whether this family offers the wall thermal condition: compressible, and not a
    /// buoyant one (which has its own optional wall temperature).
    pub fn has_wall_thermal_choice(&self) -> bool {
        let family = self.family();
        family.is_compressible() && !family.is_buoyant()
    }

    /// ADV-05: the validated wall thermal condition; `Ok(None)` for a family without the choice.
    pub fn wall_thermal_inputs(
        &self,
    ) -> Result<Option<crate::wall_thermal::WallThermal>, Vec<FieldError>> {
        use crate::wall_thermal::{WallThermal, WallThermalKind};
        if !self.has_wall_thermal_choice() {
            return Ok(None);
        }
        match self.wall_thermal {
            WallThermalKind::Adiabatic => Ok(Some(WallThermal::Adiabatic)),
            WallThermalKind::Isothermal => parse_positive(
                &self.wall_temperature_text,
                FieldId::WallTemperature,
                ui_text::tr!("case_writer.wizard_state.wall_temperature"),
                "K",
                "300",
                None,
            )
            .map(|temperature_k| Some(WallThermal::Isothermal { temperature_k }))
            .map_err(|e| vec![e]),
            WallThermalKind::RadiativeEquilibrium => {
                let emissivity = parse_positive(
                    &self.wall_emissivity_text,
                    FieldId::WallEmissivity,
                    ui_text::tr!("case_writer.wizard_state.wall_emissivity"),
                    ui_text::tr!("case_writer.wizard_state.no_unit"),
                    "0.8",
                    Some(1.0),
                );
                let surroundings = parse_positive(
                    &self.surroundings_temperature_text,
                    FieldId::SurroundingsTemperature,
                    ui_text::tr!("case_writer.wizard_state.surroundings_temperature"),
                    "K",
                    "250",
                    None,
                );
                match (emissivity, surroundings) {
                    (Ok(emissivity), Ok(surroundings_k)) => {
                        Ok(Some(WallThermal::RadiativeEquilibrium {
                            emissivity,
                            surroundings_k,
                        }))
                    }
                    (e, s) => Err([e.err(), s.err()].into_iter().flatten().collect()),
                }
            }
        }
    }

    /// ADV-16: a moving ground slides along the wall, so the freestream may not have an angle
    /// of attack (that would blow through the ground).
    fn moving_ground_error(&self) -> Option<FieldError> {
        let moving = self
            .patch_roles
            .iter()
            .any(|p| p.velocity_condition == Some(FieldCondition::MovingGround));
        let alpha = self
            .controls
            .angle_of_attack_text
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0);
        (moving && alpha != 0.0).then(|| {
            FieldError::field(
                FieldId::AngleOfAttack,
                ui_text::tr!("case_writer.wizard_state.a_moving_ground_needs_an_angle").to_string(),
            )
        })
    }

    /// ADV-02: the warning for a compressible family whose stagnation temperature is above the
    /// limit, once the inlet speed and the freestream temperature are valid.
    pub fn nonequilibrium_warning(&self) -> Option<String> {
        if !self.family().is_compressible() {
            return None;
        }
        let speed = self.physical_inputs().ok()?.inlet_velocity_mps;
        let thermo = self.thermo_inputs().ok()??;
        let gamma = AIR_CP / (AIR_CP - UNIVERSAL_GAS_CONSTANT / AIR_MOLAR_MASS);
        crate::nonequilibrium::nonequilibrium_warning(
            speed / thermo.speed_of_sound(),
            thermo.temperature_k,
            gamma,
            AIR_CP,
        )
    }

    /// ADV-15: the warning for a steady family at a high angle of attack, where the flow
    /// separates and a steady solver may not converge.
    pub fn separated_flow_warning(&self) -> Option<SeparatedFlowWarning> {
        let family = self.family();
        if family.is_transient() {
            return None;
        }
        let offer = family.transient_counterpart();
        if offer == family {
            return None;
        }
        let alpha = self
            .controls
            .angle_of_attack_text
            .trim()
            .parse::<f64>()
            .ok()?;
        if alpha.abs() < STALL_WARNING_ANGLE_DEG || alpha.is_nan() {
            return None;
        }
        Some(SeparatedFlowWarning {
            offer,
            message: ui_text::tr!(
                "case_writer.wizard_state.angle_of_attack_deg_is_deg",
                alpha = alpha,
                STALL_WARNING_ANGLE_DEG = STALL_WARNING_ANGLE_DEG,
                v2406_application = family.v2406_application(),
                v2406_application2 = offer.v2406_application()
            ),
        })
    }

    /// ADV-15: takes the offered time-accurate family.
    pub fn switch_to_transient(&mut self) {
        let offer = self.family().transient_counterpart();
        self.apply_family_change(offer, None);
    }

    /// ADV-13: the warning for a compressible family below Mach 0.3, once the inlet speed and
    /// the freestream temperature are valid. `None` otherwise.
    pub fn low_mach_warning(&self) -> Option<LowMachWarning> {
        let family = self.family();
        // The density-based solver is the right one at any Mach number it is chosen for.
        if !family.is_compressible()
            || family.is_density_based()
            || family.is_buoyant()
            || family.is_reacting()
        {
            return None;
        }
        let speed = self.physical_inputs().ok()?.inlet_velocity_mps;
        let mach = speed / self.thermo_inputs().ok()??.speed_of_sound();
        if mach >= crate::atmosphere::INCOMPRESSIBLE_MACH_LIMIT {
            return None;
        }
        let offer = family.incompressible_counterpart();
        Some(LowMachWarning {
            mach,
            offer,
            message: ui_text::tr!(
                "case_writer.wizard_state.the_freestream_is_at_mach_below",
                mach = format!("{:.3}", mach),
                v2406_application = offer.v2406_application(),
                v2406_application2 = family.v2406_application()
            ),
        })
    }

    /// ADV-13: takes the offered incompressible family (and the matching physics answer). The
    /// patch conditions stay: every compressible condition is also an incompressible one.
    pub fn switch_to_incompressible(&mut self) {
        let offer = self.family().incompressible_counterpart();
        self.solver_family = Some(offer);
        if let Some(physics) = self.physics.as_mut() {
            physics.physics = crate::physics::PhysicsType::Incompressible;
        }
    }

    /// The solver family, or the steady incompressible one for a wizard not started yet.
    pub fn family(&self) -> SolverFamily {
        self.solver_family
            .unwrap_or(SolverFamily::SteadyIncompressibleRans)
    }

    /// PHY-10: a transient family's validated time controls (`Ok(None)` for a steady family,
    /// whose time controls are not used and so never block it); every failure is reported.
    pub fn transient_settings(&self) -> Result<Option<TransientSettings>, Vec<FieldError>> {
        if !self.family().is_transient() {
            return Ok(None);
        }
        let c = &self.controls;
        let end = parse_positive(
            &c.end_time_text,
            FieldId::EndTime,
            ui_text::tr!("case_writer.wizard_state.end_time"),
            "s",
            "1",
            None,
        );
        let dt = parse_positive(
            &c.time_step_text,
            FieldId::TimeStep,
            ui_text::tr!("case_writer.wizard_state.time_step"),
            "s",
            "1e-4",
            None,
        );
        // A fixed-step family (icoFoam) has no Courant limit to ask for.
        let co = if self.family().adjusts_time_step() {
            // PHY-03: an LES time step targets a Courant number of 1 or less.
            let (max, example) = if self.family().is_scale_resolving() {
                (crate::les::LES_MAX_COURANT, "0.5")
            } else {
                (MAX_COURANT, "1")
            };
            parse_positive(
                &c.max_courant_text,
                FieldId::MaxCourant,
                ui_text::tr!("case_writer.wizard_state.maximum_courant_number"),
                ui_text::tr!("case_writer.wizard_state.no_unit"),
                example,
                Some(max),
            )
        } else {
            Ok(1.0)
        };
        let write = parse_positive(
            &c.write_interval_text,
            FieldId::WriteInterval,
            ui_text::tr!("case_writer.wizard_state.write_interval"),
            "s",
            "0.01",
            None,
        );
        match (end, dt, co, write) {
            (Ok(end), Ok(dt), Ok(co), Ok(write)) => {
                let mut errors = Vec::new();
                if dt > end {
                    errors.push(FieldError::field(
                        FieldId::TimeStep,
                        ui_text::tr!(
                            "case_writer.wizard_state.time_step_s_is_longer_than",
                            dt = dt,
                            end = end,
                            end2 = default_text(end / 1000.0)
                        ),
                    ));
                }
                if write > end {
                    errors.push(FieldError::field(
                        FieldId::WriteInterval,
                        ui_text::tr!(
                            "case_writer.wizard_state.write_interval_s_is_longer_than",
                            write = write,
                            end = end
                        ),
                    ));
                }
                if !errors.is_empty() {
                    return Err(errors);
                }
                Ok(Some(TransientSettings {
                    end_time_s: end,
                    time_step_s: dt,
                    max_courant: co,
                    write_interval_s: write,
                    // PHY-03: an LES run always takes its step from the Courant target.
                    adjust_time_step: (c.adjust_time_step || self.family().is_scale_resolving())
                        && self.family().adjusts_time_step(),
                }))
            }
            (end, dt, co, write) => Err([end.err(), dt.err(), co.err(), write.err()]
                .into_iter()
                .flatten()
                .collect()),
        }
    }

    /// PHY-10: a compressible family's validated freestream temperature and pressure (`Ok(None)`
    /// for an incompressible family); every failure is reported.
    pub fn thermo_inputs(&self) -> Result<Option<ThermoInputs>, Vec<FieldError>> {
        if !self.family().is_compressible() {
            return Ok(None);
        }
        let sys = self.unit_system;
        let t = parse_positive(
            &self.freestream_temperature_text,
            FieldId::FreestreamTemperature,
            ui_text::tr!("case_writer.wizard_state.freestream_temperature"),
            "K",
            ISA_SEA_LEVEL_TEMPERATURE_TEXT,
            None,
        );
        let p = parse_positive(
            &self.freestream_pressure_text,
            FieldId::FreestreamPressure,
            ui_text::tr!("case_writer.wizard_state.freestream_pressure"),
            sys.unit(Quantity::Pressure),
            &example_in(sys, Quantity::Pressure, 101_325.0),
            None,
        )
        .map(|v| sys.to_si(Quantity::Pressure, v));
        match (t, p) {
            (Ok(t), Ok(p)) => Ok(Some(ThermoInputs {
                temperature_k: t,
                pressure_pa: p,
            })),
            (t, p) => Err([t.err(), p.err()].into_iter().flatten().collect()),
        }
    }

    /// The turbulence fields the case solves for: the chosen model's, none for a laminar family.
    pub fn transported_turbulence_fields(&self) -> &'static [&'static str] {
        if self.family().is_laminar() {
            &[]
        } else if self.family().is_les() {
            self.les.sgs_model.transported_fields()
        } else {
            self.schemes.turbulence_model.transported_fields()
        }
    }

    /// Whether the turbulence intensity is an input: every RANS case; an LES case only when it
    /// makes inflow fluctuations or solves the sub-grid kinetic energy; never a laminar case.
    pub fn uses_turbulence_intensity(&self) -> bool {
        let family = self.family();
        if family.is_laminar() {
            false
        } else if family.is_les() {
            self.les.inflow == crate::les::InflowGeneration::RandomFluctuations
                || self.les.sgs_model.needs_k()
        } else {
            true
        }
    }

    /// Whether the turbulence length scale is an input: every RANS case; an LES case only when
    /// it solves the sub-grid kinetic energy (the length scale sets its inflow value).
    pub fn uses_turbulence_length_scale(&self) -> bool {
        let family = self.family();
        if family.is_laminar() {
            false
        } else if family.is_les() {
            self.les.sgs_model.needs_k()
        } else {
            true
        }
    }

    /// PHY-05: standard k-epsilon is a high-Reynolds model, so it cannot resolve the wall.
    pub fn wall_treatment_error(&self) -> Option<FieldError> {
        (!self.family().is_laminar()
            && !self.family().is_les()
            && self.wall_treatment == WallTreatment::ResolveWall
            && self.schemes.turbulence_model == TurbulenceModel::KEpsilon)
            .then(|| FieldError {
                location: ErrorLocation::WallTreatment,
                message: ui_text::tr!("case_writer.wizard_state.k_epsilon_cannot_resolve_the_wall")
                    .to_string(),
            })
    }

    /// PHY-21: the selected function objects as written — probe points in metres, the residual
    /// fields of the chosen turbulence model, and the Wall patches to sample. `Err` naming the
    /// problem and the fix: probes with no valid points, or surface sampling with no Wall patch.
    pub fn function_objects_config(
        &self,
        unit: Option<LengthUnit>,
    ) -> Result<crate::function_objects::FunctionObjectsConfig, Vec<FieldError>> {
        let choices = &self.function_objects;
        let mut errors = Vec::new();
        let probes = if choices.probes {
            match parse_probe_locations(&choices.probe_locations_text, unit) {
                Ok(points) => Some(points),
                Err(e) => {
                    errors.push(e);
                    None
                }
            }
        } else {
            None
        };
        let residual_fields = choices.residuals.then(|| {
            ["p", "U"]
                .iter()
                .chain(self.transported_turbulence_fields())
                .map(|f| f.to_string())
                .collect()
        });
        let min_max_fields = choices.field_min_max.then(|| {
            ["p", "U"]
                .iter()
                .chain(self.transported_turbulence_fields())
                .map(|f| f.to_string())
                .collect()
        });
        let surface_patches = if choices.surface_sampling {
            let walls: Vec<String> = self
                .patch_roles
                .iter()
                .filter(|p| p.constraint_type().is_none() && p.role == Some(PatchRole::Wall))
                .map(|p| p.patch_name.clone())
                .collect();
            if walls.is_empty() {
                errors.push(FieldError {
                    location: ErrorLocation::FunctionObjects,
                    message: ui_text::tr!(
                        "case_writer.wizard_state.surface_sampling_needs_a_wall_patch"
                    )
                    .to_string(),
                });
            }
            Some(walls)
        } else {
            None
        };
        let surface_average_patches = if choices.surface_averages {
            let flow: Vec<String> = self
                .patch_roles
                .iter()
                .filter(|p| {
                    p.constraint_type().is_none()
                        && matches!(p.role, Some(PatchRole::Inlet | PatchRole::Outlet))
                })
                .map(|p| p.patch_name.clone())
                .collect();
            if flow.is_empty() {
                errors.push(FieldError {
                    location: ErrorLocation::FunctionObjects,
                    message: ui_text::tr!(
                        "case_writer.wizard_state.surface_averages_need_an_inlet_or"
                    )
                    .to_string(),
                });
            }
            Some(flow)
        } else {
            None
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(crate::function_objects::FunctionObjectsConfig {
            probes,
            residual_fields,
            // PHY-03: an LES case always averages, from the time the user chose.
            field_average: choices.field_average || self.family().is_scale_resolving(),
            field_average_start: self
                .family()
                .is_scale_resolving()
                .then(|| self.les.averaging_start_text.trim().parse::<f64>().ok())
                .flatten(),
            surface_patches,
            min_max_fields,
            surface_average_patches,
        })
    }

    /// PHY-16: the angle of attack and sideslip errors (Boundary Conditions step).
    pub fn flow_angle_errors(&self) -> Vec<FieldError> {
        [
            parse_angle(
                &self.controls.angle_of_attack_text,
                FieldId::AngleOfAttack,
                ui_text::tr!("case_writer.wizard_state.angle_of_attack"),
            )
            .err(),
            parse_angle(
                &self.controls.sideslip_text,
                FieldId::Sideslip,
                ui_text::tr!("case_writer.wizard_state.sideslip_angle"),
            )
            .err(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// PHY-07: the solver-control errors (Numerics step), in on-screen order.
    pub fn solver_control_errors(&self) -> Vec<FieldError> {
        self.solver_settings().err().unwrap_or_default()
    }

    /// PHY-07 / PHY-16: the validated flow angles and solver controls; every failure is reported.
    pub fn solver_settings(&self) -> Result<SolverSettings, Vec<FieldError>> {
        let c = &self.controls;
        let alpha = parse_angle(
            &c.angle_of_attack_text,
            FieldId::AngleOfAttack,
            ui_text::tr!("case_writer.wizard_state.angle_of_attack"),
        );
        let beta = parse_angle(
            &c.sideslip_text,
            FieldId::Sideslip,
            ui_text::tr!("case_writer.wizard_state.sideslip_angle"),
        );
        let iterations = parse_iterations(&c.iterations_text);
        let residual = |text: &str, id, name| parse_fraction(text, id, name, "1e-5", 1.0, false);
        let relaxation = |text: &str, id, name| parse_fraction(text, id, name, "0.7", 1.0, true);
        let rp = residual(
            &c.residual_p_text,
            FieldId::ResidualTargetP,
            ui_text::tr!("case_writer.wizard_state.residual_target_for_p"),
        );
        let ru = residual(
            &c.residual_u_text,
            FieldId::ResidualTargetU,
            ui_text::tr!("case_writer.wizard_state.residual_target_for_u"),
        );
        let rt = residual(
            &c.residual_turbulence_text,
            FieldId::ResidualTargetTurbulence,
            ui_text::tr!("case_writer.wizard_state.residual_target_for_the_turbulence_fields"),
        );
        let xp = relaxation(
            &c.relaxation_p_text,
            FieldId::RelaxationP,
            ui_text::tr!("case_writer.wizard_state.relaxation_factor_for_p"),
        );
        let xu = relaxation(
            &c.relaxation_u_text,
            FieldId::RelaxationU,
            ui_text::tr!("case_writer.wizard_state.relaxation_factor_for_u"),
        );
        let xt = relaxation(
            &c.relaxation_turbulence_text,
            FieldId::RelaxationTurbulence,
            ui_text::tr!("case_writer.wizard_state.relaxation_factor_for_the_turbulence"),
        );
        match (alpha, beta, iterations, rp, ru, rt, xp, xu, xt) {
            (Ok(a), Ok(b), Ok(n), Ok(rp), Ok(ru), Ok(rt), Ok(xp), Ok(xu), Ok(xt)) => {
                Ok(SolverSettings {
                    angle_of_attack_deg: a,
                    sideslip_deg: b,
                    iterations: n,
                    residual_p: rp,
                    residual_u: ru,
                    residual_turbulence: rt,
                    relaxation_p: xp,
                    relaxation_u: xu,
                    relaxation_turbulence: xt,
                    simplec: c.simplec,
                })
            }
            (a, b, n, rp, ru, rt, xp, xu, xt) => {
                // The angles are reported by the Boundary Conditions step; the rest here.
                let _ = (a, b);
                Err([
                    n.err(),
                    rp.err(),
                    ru.err(),
                    rt.err(),
                    xp.err(),
                    xu.err(),
                    xt.err(),
                ]
                .into_iter()
                .flatten()
                .collect())
            }
        }
    }

    /// TOR-04-PAzJ5Rl: whether any non-constraint patch has the Wall role — the patches the
    /// `forceCoeffs` function object integrates over.
    pub fn has_wall_patch(&self) -> bool {
        self.patch_roles
            .iter()
            .any(|p| p.constraint_type().is_none() && p.role == Some(PatchRole::Wall))
    }

    /// TOR-03-U7VCOFp / TOR-03-N4s1gMg / TOR-03-Wd0rSt2 / TOR-03-hwXMIep / TOR-03-96e74mF: the
    /// validated force and moment references, converted to SI — `Ok(None)` while monitoring is
    /// off (nothing required, no forces/forceCoeffs written). With monitoring on, every input is
    /// required (none is prefilled or defaulted) and every failure is reported, in on-screen
    /// order: moment centre X, Y, Z, freestream density, reference length, reference area, drag
    /// direction, lift direction. `unit` is the project's length unit; lengths are entered in it.
    pub fn force_references(
        &self,
        unit: Option<LengthUnit>,
    ) -> Result<Option<ForceReferences>, Vec<FieldError>> {
        if !self.force_monitoring {
            return Ok(None);
        }
        let mut errors = Vec::new();
        if !self.has_wall_patch() {
            errors.push(FieldError {
                location: ErrorLocation::ForceMonitoring,
                message: ui_text::tr!(
                    "case_writer.wizard_state.force_and_moment_monitoring_needs_a"
                )
                .to_string(),
            });
        }
        let Some(unit) = unit else {
            errors.push(FieldError {
                location: ErrorLocation::ForceMonitoring,
                message: ui_text::tr!("case_writer.wizard_state.the_project_has_no_length_unit_2")
                    .to_string(),
            });
            return Err(errors);
        };
        let u = unit.label();

        let axes = ["X", "Y", "Z"];
        let ids = [
            FieldId::MomentCentreX,
            FieldId::MomentCentreY,
            FieldId::MomentCentreZ,
        ];
        let mut centre = [0.0; 3];
        let mut centre_ok = true;
        for i in 0..3 {
            match parse_signed(
                &self.moment_centre_text[i],
                ids[i],
                &ui_text::tr!("case_writer.wizard_state.moment_centre", i = axes[i]),
                u,
            ) {
                Ok(v) => centre[i] = unit.to_metres(v),
                Err(e) => {
                    centre_ok = false;
                    errors.push(e);
                }
            }
        }
        let density = parse_density(&self.freestream_density_text, self.unit_system);
        let length = parse_positive(
            &self.reference_length_text,
            FieldId::ReferenceLength,
            ui_text::tr!("case_writer.wizard_state.reference_length"),
            u,
            "1",
            None,
        );
        let area = parse_positive(
            &self.reference_area_text,
            FieldId::ReferenceArea,
            ui_text::tr!("case_writer.wizard_state.reference_area"),
            &format!("{u}^2"),
            "1",
            None,
        );
        let computed = self.computed_force_axes();
        let drag = if self.force_axes_follow_inflow() {
            Ok(computed.0)
        } else {
            parse_direction(
                &self.drag_direction_text,
                FieldId::DragDirection,
                ui_text::tr!("case_writer.wizard_state.drag_direction"),
                "(1, 0, 0)",
                ui_text::tr!("case_writer.wizard_state.drag_direction_cannot_be_zero_enter"),
            )
        };
        let lift = if self.force_axes_follow_inflow() {
            Ok(computed.1)
        } else {
            parse_direction(
                &self.lift_direction_text,
                FieldId::LiftDirection,
                ui_text::tr!("case_writer.wizard_state.lift_direction"),
                "(0, 0, 1)",
                ui_text::tr!("case_writer.wizard_state.lift_direction_cannot_be_zero_enter"),
            )
        };
        // TOR-03-96e74mF: only a pair of valid, non-zero directions can be judged perpendicular.
        let lift = match (&drag, lift) {
            (Ok(d), Ok(l)) if dot(*d, l).abs() > PERPENDICULAR_TOLERANCE => Err(FieldError::field(
                FieldId::LiftDirection,
                ui_text::tr!("case_writer.wizard_state.lift_direction_must_be_perpendicular_to")
                    .to_string(),
            )),
            (_, l) => l,
        };
        let p_ref = parse_reference_pressure(&self.reference_pressure_text, self.unit_system);
        let density = density.map_err(|e| errors.push(e)).ok();
        let p_ref = p_ref.map_err(|e| errors.push(e)).ok();
        let length = length.map_err(|e| errors.push(e)).ok();
        let area = area.map_err(|e| errors.push(e)).ok();
        let drag = drag.map_err(|e| errors.push(e)).ok();
        let lift = lift.map_err(|e| errors.push(e)).ok();
        if !errors.is_empty() || !centre_ok {
            return Err(errors);
        }
        let (Some(rho_inf), Some(l), Some(a), Some(drag_dir), Some(lift_dir), Some(p_ref_pa)) =
            (density, length, area, drag, lift, p_ref)
        else {
            return Err(errors);
        };
        Ok(Some(ForceReferences {
            moment_centre_m: centre,
            rho_inf,
            l_ref_m: unit.to_metres(l),
            a_ref_m2: unit.area_to_square_metres(a),
            drag_dir,
            lift_dir,
            p_ref_pa,
            pitch_axis: if self.force_axes_follow_inflow() {
                computed.2
            } else {
                unit_vector(cross(lift_dir, drag_dir))
            },
        }))
    }

    /// PHY-26: whether the force axes follow the inflow (alpha, beta).
    pub fn force_axes_follow_inflow(&self) -> bool {
        !self.force_axes_typed
    }

    /// PHY-26: the wind axes `(drag, lift, pitch)` of the typed angle of attack and sideslip
    /// (an unreadable angle counts as 0 — its error is reported on the flow-angle fields).
    pub fn computed_force_axes(&self) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let angle = |text: &str, id, name| parse_angle(text, id, name).unwrap_or(0.0);
        wind_axes(
            angle(
                &self.controls.angle_of_attack_text,
                FieldId::AngleOfAttack,
                ui_text::tr!("case_writer.wizard_state.angle_of_attack"),
            ),
            angle(
                &self.controls.sideslip_text,
                FieldId::Sideslip,
                ui_text::tr!("case_writer.wizard_state.sideslip_angle"),
            ),
        )
    }

    /// The Numerics step's errors: the schemes, then the PHY-07 solver controls.
    pub fn numerics_errors(&self) -> Vec<FieldError> {
        [
            scheme_error(
                &self.schemes.div_scheme,
                FieldId::DivScheme,
                ui_text::tr!("case_writer.wizard_state.divergence_scheme"),
                // not-ui-text: OpenFOAM scheme name
                "Gauss upwind",
            ),
            scheme_error(
                &self.schemes.grad_scheme,
                FieldId::GradScheme,
                ui_text::tr!("case_writer.wizard_state.gradient_scheme"),
                // not-ui-text: OpenFOAM scheme name
                "Gauss linear",
            ),
            scheme_error(
                &self.schemes.laplacian_scheme,
                FieldId::LaplacianScheme,
                ui_text::tr!("case_writer.wizard_state.laplacian_scheme"),
                // not-ui-text: OpenFOAM scheme name
                "Gauss linear corrected",
            ),
        ]
        .into_iter()
        .flatten()
        .chain(self.solver_control_errors())
        .chain(self.transient_settings().err().unwrap_or_default())
        .chain(self.les_errors())
        .chain(self.des_errors())
        .chain(self.initial_conditions_error())
        .collect()
    }

    /// PHY-03: an LES run needs the time its averaging starts, with no default: blank, not a
    /// number, negative, or not before the end time is an error naming the field and the fix.
    pub fn les_errors(&self) -> Vec<FieldError> {
        if !self.family().is_scale_resolving() {
            return Vec::new();
        }
        let text = self.les.averaging_start_text.trim();
        let example = default_text(
            self.controls
                .end_time_text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|e| e.is_finite() && *e > 0.0)
                .map_or(0.5, |e| e / 2.0),
        );
        let error = |message: String| vec![FieldError::field(FieldId::AveragingStart, message)];
        if text.is_empty() {
            return error(ui_text::tr!(
                "case_writer.wizard_state.averaging_start_time_is_required_enter",
                example = example
            ));
        }
        let Some(start) = text.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            return error(ui_text::tr!(
                "case_writer.wizard_state.averaging_start_time_must_be_a",
                example = example
            ));
        };
        if start < 0.0 {
            return error(ui_text::tr!(
                "case_writer.wizard_state.averaging_start_time_must_not_be",
                example = example
            ));
        }
        match self.controls.end_time_text.trim().parse::<f64>() {
            Ok(end) if end.is_finite() && start >= end => error(ui_text::tr!(
                "case_writer.wizard_state.averaging_start_time_s_is_not",
                start = start,
                end = end,
                example = example
            )),
            _ => Vec::new(),
        }
    }

    /// PHY-04: a DES case is built on the Spalart-Allmaras or the k-omega SST model (k-epsilon
    /// has no DES form), and the separated-region cell size and shear-layer thickness, when
    /// typed, must be positive numbers.
    pub fn des_errors(&self) -> Vec<FieldError> {
        if !self.family().is_des() {
            return Vec::new();
        }
        let mut errors = Vec::new();
        if self.schemes.turbulence_model == TurbulenceModel::KEpsilon {
            errors.push(FieldError {
                location: ErrorLocation::TurbulenceModel,
                message: ui_text::tr!(
                    "case_writer.wizard_state.detached_eddy_simulation_is_built_on"
                )
                .to_string(),
            });
        }
        errors.extend(self.des_length_inputs().err().unwrap_or_default());
        errors
    }

    /// PHY-04: the separated-region cell size and the shear-layer thickness in metres: `Some`
    /// for each that is typed. Errors name the field and the fix.
    #[allow(clippy::type_complexity)]
    pub fn des_length_inputs(&self) -> Result<(Option<f64>, Option<f64>), Vec<FieldError>> {
        let sys = self.unit_system;
        let one = |text: &str, id: FieldId, name: &str, example: f64| {
            if text.trim().is_empty() {
                return Ok(None);
            }
            parse_positive(
                text,
                id,
                name,
                sys.unit(Quantity::Length),
                &example_in(sys, Quantity::Length, example),
                None,
            )
            .map(|v| Some(sys.to_si(Quantity::Length, v)))
        };
        let cell = one(
            &self.des.separated_cell_size_text,
            FieldId::SeparatedCellSize,
            ui_text::tr!("case_writer.wizard_state.separated_region_cell_size"),
            0.001,
        );
        let thickness = one(
            &self.des.shear_layer_thickness_text,
            FieldId::ShearLayerThickness,
            ui_text::tr!("case_writer.wizard_state.shear_layer_thickness"),
            0.02,
        );
        match (cell, thickness) {
            (Ok(c), Ok(t)) => Ok((c, t)),
            (c, t) => Err([c.err(), t.err()].into_iter().flatten().collect()),
        }
    }

    /// PHY-04: the grey-area warning of a DES case (`les::grey_area_warning`), when both the
    /// cell size and the shear-layer thickness are typed: a warning, never an error.
    pub fn des_warnings(&self) -> Vec<String> {
        if !self.family().is_des() {
            return Vec::new();
        }
        match self.des_length_inputs() {
            Ok((Some(cell), Some(thickness))) => crate::les::grey_area_warning(cell, thickness)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// PHY-17: the name of the previous case's folder a mapped start maps from.
    pub fn map_source_name(&self) -> Option<String> {
        self.map_source
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    }

    /// PHY-17: a mapped start needs the previous case to map from.
    pub fn initial_conditions_error(&self) -> Option<FieldError> {
        // PHY-10: potentialFoam solves for an incompressible (kinematic) pressure, which would
        // overwrite a compressible case's absolute pressure.
        if self.family().is_compressible()
            && self.initial_condition == crate::initial_conditions::InitialCondition::PotentialFlow
        {
            return Some(FieldError {
                location: ErrorLocation::InitialConditions,
                message: ui_text::tr!("case_writer.wizard_state.a_potential_flow_start_is_for")
                    .to_string(),
            });
        }
        (self.initial_condition == crate::initial_conditions::InitialCondition::MapFromPrevious
            && self.map_source.is_none())
        .then(|| FieldError {
            location: ErrorLocation::InitialConditions,
            message: ui_text::tr!("case_writer.wizard_state.there_is_no_previous_case_to")
                .to_string(),
        })
    }

    /// Parses and validates every physical input; all failures are reported, in field order.
    pub fn physical_inputs(&self) -> Result<PhysicalInputs, Vec<FieldError>> {
        let sys = self.unit_system;
        let si = |q: Quantity| move |v: f64| sys.to_si(q, v);
        let velocity = parse_positive(
            &self.inlet_velocity_text,
            FieldId::InletVelocity,
            ui_text::tr!("case_writer.wizard_state.inlet_velocity"),
            sys.unit(Quantity::Velocity),
            &example_in(sys, Quantity::Velocity, 10.0),
            None,
        )
        .map(si(Quantity::Velocity));
        // A laminar family has no turbulence inputs: they are not asked for, and the values
        // carried here (never written) only keep the type whole.
        let intensity = if !self.uses_turbulence_intensity() {
            Ok(0.0)
        } else {
            parse_positive(
                &self.turbulence_intensity_text,
                FieldId::TurbulenceIntensity,
                ui_text::tr!("case_writer.wizard_state.turbulence_intensity"),
                "%",
                "5",
                Some(100.0),
            )
        };
        let length = if !self.uses_turbulence_length_scale() {
            Ok(0.0)
        } else {
            parse_positive(
                &self.turbulence_length_scale_text,
                FieldId::TurbulenceLengthScale,
                ui_text::tr!("case_writer.wizard_state.turbulence_length_scale"),
                sys.unit(Quantity::Length),
                &example_in(sys, Quantity::Length, 0.01),
                None,
            )
            .map(si(Quantity::Length))
        };
        // Free-surface flow of water and air: the viscosities are the two fluids' own.
        let nu = if self.family().has_fixed_fluid() {
            Ok(if self.family().is_vof() {
                VOF_WATER_NU
            } else {
                REACTING_NU
            })
        } else {
            parse_positive(
                &self.kinematic_viscosity_text,
                FieldId::KinematicViscosity,
                ui_text::tr!("case_writer.wizard_state.kinematic_viscosity"),
                sys.unit(Quantity::KinematicViscosity),
                &example_in(sys, Quantity::KinematicViscosity, 1.5e-5),
                None,
            )
            .map(si(Quantity::KinematicViscosity))
        };
        match (velocity, intensity, length, nu) {
            (Ok(u), Ok(i), Ok(l), Ok(nu)) => Ok(PhysicalInputs {
                inlet_velocity_mps: u,
                turbulence_intensity_percent: i,
                turbulence_length_scale_m: l,
                kinematic_viscosity_m2ps: nu,
            }),
            (u, i, l, nu) => Err([u.err(), i.err(), l.err(), nu.err()]
                .into_iter()
                .flatten()
                .collect()),
        }
    }

    /// TOR-03-sQ3UyPe: every required field across every step, independent of which step is
    /// currently showing. `unit` is the project's length unit.
    pub fn all_errors(&self, unit: Option<LengthUnit>) -> Vec<FieldError> {
        let mut errors = self.patch_role_errors();
        errors.extend(self.boundary_condition_errors(unit));
        errors.extend(self.numerics_errors());
        errors
    }
}

// ---- Change-history field names (Epic notBBDU, TOR-06-euXu5ZG / TOR-06-iTPXv3J) ------------

/// The change-history name of each user-editable, non-patch wizard text field, in on-screen
/// order. These are the `field` of every recorded edit and what a replayed case is applied back
/// by. The first `PHYSICAL_HISTORY_FIELDS` are the fluid/inflow values; the force and moment
/// references follow (Epic KkBQccl: lengths in the project's unit, hence no unit in the name);
/// the schemes are last (from `SCHEME_HISTORY_FIELDS_START`).
// not-ui-text-block: change-history field names, saved and matched
pub const HISTORY_FIELDS: [(FieldId, &str); 26] = [
    (FieldId::InletVelocity, "Inlet velocity (m/s)"),
    (FieldId::TurbulenceIntensity, "Turbulence intensity (%)"),
    (
        FieldId::TurbulenceLengthScale,
        "Turbulence length scale (m)",
    ),
    (FieldId::KinematicViscosity, "Kinematic viscosity (m^2/s)"),
    (FieldId::MomentCentreX, "Moment centre X"),
    (FieldId::MomentCentreY, "Moment centre Y"),
    (FieldId::MomentCentreZ, "Moment centre Z"),
    (FieldId::FreestreamDensity, "Freestream density (kg/m^3)"),
    (FieldId::ReferenceLength, "Reference length"),
    (FieldId::ReferenceArea, "Reference area"),
    (FieldId::DragDirection, "Drag direction"),
    (FieldId::LiftDirection, "Lift direction"),
    (FieldId::ReferencePressure, "Reference pressure (Pa)"),
    (FieldId::DivScheme, "Divergence scheme"),
    (FieldId::GradScheme, "Gradient scheme"),
    (FieldId::LaplacianScheme, "Laplacian scheme"),
    (FieldId::AngleOfAttack, "Angle of attack (deg)"),
    (FieldId::Sideslip, "Sideslip angle (deg)"),
    (FieldId::Iterations, "Number of iterations"),
    (FieldId::ResidualTargetP, "Residual target p"),
    (FieldId::ResidualTargetU, "Residual target U"),
    (
        FieldId::ResidualTargetTurbulence,
        "Residual target turbulence",
    ),
    (FieldId::RelaxationP, "Relaxation factor p"),
    (FieldId::RelaxationU, "Relaxation factor U"),
    (
        FieldId::RelaxationTurbulence,
        "Relaxation factor turbulence",
    ),
    (FieldId::ProbeLocations, "Probe locations"),
];

/// How many leading `HISTORY_FIELDS` are the fluid/inflow values.
pub const PHYSICAL_HISTORY_FIELDS: usize = 4;
/// Where the scheme entries start in `HISTORY_FIELDS`.
pub const SCHEME_HISTORY_FIELDS_START: usize = 13;
/// Where the PHY-07 / PHY-16 flow-angle and solver-control entries start in `HISTORY_FIELDS`.
pub const SOLVER_CONTROL_HISTORY_FIELDS_START: usize = 16;

/// PHY-10: the change-history names of a transient family's time controls, recorded only
/// while the family is transient.
// not-ui-text-block: change-history field names, saved and matched
pub const TRANSIENT_HISTORY_FIELDS: [(FieldId, &str); 4] = [
    (FieldId::EndTime, "End time (s)"),
    (FieldId::TimeStep, "Time step (s)"),
    (FieldId::MaxCourant, "Maximum Courant number"),
    (FieldId::WriteInterval, "Write interval (s)"),
];

/// PHY-10: the change-history names of a compressible family's freestream state, recorded
/// only while the family is compressible.
// not-ui-text-block: change-history field names, saved and matched
pub const THERMO_HISTORY_FIELDS: [(FieldId, &str); 2] = [
    (FieldId::FreestreamTemperature, "Freestream temperature (K)"),
    (FieldId::FreestreamPressure, "Freestream pressure"),
];

/// PHY-10: the change-history names of a buoyant family's gravity and wall temperature,
/// recorded only while the family is buoyant.
// not-ui-text-block: change-history field names, saved and matched
pub const BUOYANT_HISTORY_FIELDS: [(FieldId, &str); 2] = [
    (FieldId::Gravity, "Gravity (m/s^2)"),
    (FieldId::WallTemperature, "Wall temperature (K)"),
];

/// ADV-05: the change-history name of the wall thermal condition, and of its inputs; recorded
/// only for a family that offers the choice.
// not-ui-text-block: saved change-history name or value
pub const WALL_THERMAL_FIELD: &str = "Wall thermal condition";
// not-ui-text-block: change-history field names, saved and matched
pub const WALL_THERMAL_HISTORY_FIELDS: [(FieldId, &str); 3] = [
    (FieldId::WallTemperature, "Wall temperature (K)"),
    (FieldId::WallEmissivity, "Wall emissivity"),
    (
        FieldId::SurroundingsTemperature,
        "Surroundings temperature (K)",
    ),
];

/// Water at 20 C: kinematic viscosity (m^2/s), density (kg/m^3) and, with air's, the surface
/// tension (N/m) of the free-surface (interFoam) case.
pub const VOF_WATER_NU: f64 = 1e-6;
pub const VOF_WATER_RHO: f64 = 1000.0;
pub const VOF_AIR_NU: f64 = 1.48e-5;
pub const VOF_AIR_RHO: f64 = 1.0;
pub const VOF_SURFACE_TENSION: f64 = 0.07;

/// PHY-10: the change-history names of a reacting family's mixture inputs.
// not-ui-text-block: change-history field names, saved and matched
pub const REACTING_HISTORY_FIELDS: [(FieldId, &str); 2] = [
    (FieldId::FuelMassFraction, "Fuel mass fraction"),
    (FieldId::IgnitionTemperature, "Ignition temperature (K)"),
];

/// The mixture a reacting case is started with: lean methane/air (the stoichiometric methane
/// mass fraction is 0.055), in a domain of 1500 K gas.
pub const DEFAULT_FUEL_MASS_FRACTION_TEXT: &str = "0.05";
pub const DEFAULT_IGNITION_TEMPERATURE_TEXT: &str = "1500";
pub const MAX_FUEL_MASS_FRACTION: f64 = 0.3;
pub const MAX_IGNITION_TEMPERATURE: f64 = 3500.0;
/// The mass fraction of oxygen in air; the rest is nitrogen (argon is counted as nitrogen).
pub const AIR_OXYGEN_MASS_FRACTION: f64 = 0.233;
/// A reacting case's placeholder kinematic viscosity (m^2/s): the mixture's own comes from the
/// Sutherland law, this is never written.
pub const REACTING_NU: f64 = 1.5e-5;

/// The gravity written when a buoyant case is started: standard gravity pulling toward -y.
pub const DEFAULT_GRAVITY_TEXT: &str = "0 -9.81 0";

/// PHY-03: the Courant target an LES case starts at when the family is chosen over one whose
/// target is above 1 (or unset).
pub const LES_DEFAULT_MAX_COURANT_TEXT: &str = "0.5";

/// PHY-03: the change-history names of an LES case's text inputs, recorded only for an LES
/// family.
pub const LES_HISTORY_FIELDS: [(FieldId, &str); 1] =
    [(FieldId::AveragingStart, crate::les::AVERAGING_START_FIELD)];

/// PHY-04: the change-history names of a DES case's text inputs, recorded only for a DES family.
pub const DES_HISTORY_FIELDS: [(FieldId, &str); 2] = [
    (
        FieldId::SeparatedCellSize,
        crate::les::SEPARATED_CELL_SIZE_FIELD,
    ),
    (
        FieldId::ShearLayerThickness,
        crate::les::SHEAR_LAYER_THICKNESS_FIELD,
    ),
];

/// PHY-10: the change-history name of the adjustable time step choice.
// not-ui-text-block: saved change-history name or value
pub const ADJUST_TIME_STEP_FIELD: &str = "Adjust time step to the Courant limit";

/// PHY-06: the change-history name of the time scheme choice.
// not-ui-text-block: saved change-history name or value
pub const TIME_SCHEME_FIELD: &str = "Time scheme";

/// PHY-07: the change-history name of the SIMPLEC choice.
// not-ui-text-block: saved change-history name or value
pub const SIMPLEC_FIELD: &str = "SIMPLEC";

/// TOR-03-U7VCOFp: the change-history name of the "Monitor forces and moments" choice.
// not-ui-text-block: saved change-history name or value
pub const FORCE_MONITORING_FIELD: &str = "Monitor forces and moments";
/// PHY-26: the change-history name of the "Force axes follow the inflow (alpha, beta)" choice.
// not-ui-text-block: saved change-history name or value
pub const FORCE_AXES_FOLLOW_FIELD: &str = "Force axes follow the inflow (alpha, beta)";
// not-ui-text-block: saved change-history value
const FORCE_MONITORING_ON: &str = "On";
// not-ui-text-block: saved change-history value
const FORCE_MONITORING_OFF: &str = "Off";

/// History names recorded before Epic KkBQccl, when the reference values were metres. Replaying
/// one sets the metre text and clears `reference_lengths_in_project_unit`, so
/// `migrate_legacy_reference_units` converts it to the project's unit.
// not-ui-text-block: change-history field names, saved and matched
const LEGACY_REFERENCE_FIELDS: [(FieldId, &str); 2] = [
    (FieldId::ReferenceLength, "Reference length (m)"),
    (FieldId::ReferenceArea, "Reference area (m^2)"),
];

/// The change-history name of the turbulence-model selection.
// not-ui-text-block: saved change-history name or value
pub const TURBULENCE_MODEL_FIELD: &str = "Turbulence model";

/// How an unassigned patch role is written in the change history.
// not-ui-text-block: saved change-history name or value
pub const UNASSIGNED_ROLE: &str = "Unassigned";

/// The change-history name of one patch's role field.
pub fn patch_role_field(patch_name: &str) -> String {
    ui_text::tr!(
        "case_writer.wizard_state.patch_role",
        patch_name = patch_name
    )
}

/// PHY-14: how an unchosen (role default) condition type is written in the change history.
// not-ui-text-block: saved change-history name or value
pub const DEFAULT_CONDITION: &str = "Default";

/// PHY-14: the change-history name of one patch's condition type for `field`
/// ("U condition (outlet)").
pub fn patch_condition_field(field: BoundaryField, patch_name: &str) -> String {
    // not-ui-text: change-history field name
    format!("{} condition ({patch_name})", field.file())
}

/// The inflow boundary-condition values: their validity depends on the patch that receives
/// them (the Inlet/Freestream-role patch), so their recorded edits reference that patch.
pub fn depends_on_inflow_patch(field: &str) -> bool {
    HISTORY_FIELDS[..3].iter().any(|(_, name)| *name == field)
}

impl PatchRole {
    /// The role whose `label()` is `label`.
    pub fn from_label(label: &str) -> Option<PatchRole> {
        PatchRole::ALL.into_iter().find(|r| r.label() == label)
    }
}

impl TurbulenceModel {
    /// The model whose OpenFOAM `name()` is `name`.
    pub fn from_name(name: &str) -> Option<TurbulenceModel> {
        TurbulenceModel::ALL.into_iter().find(|m| m.name() == name)
    }
}

impl WizardState {
    /// PHY-13: what changing the solver family to `to` does to this case, worked out on a
    /// copy (this state is not touched): the settings the new family does not have (removed),
    /// the ones it adds, the ones both have whose value differs, and the case files written for
    /// the old and the new family. Everything the user typed that both families keep stays.
    pub fn family_change_preview(
        &self,
        to: SolverFamily,
        chord_m: Option<f64>,
        unit: Option<LengthUnit>,
    ) -> FamilyChange {
        let mut after = self.clone();
        after.apply_family_change(to, chord_m);
        let before_values = self.applicable_history_values();
        let after_values = after.applicable_history_values();
        let find = |list: &[(String, String)], name: &str| {
            list.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
        };
        let mut change = FamilyChange {
            from: self.family(),
            to,
            removed: Vec::new(),
            added: Vec::new(),
            changed: Vec::new(),
            files_known: false,
            files_removed: Vec::new(),
            files_added: Vec::new(),
        };
        for (name, old) in &before_values {
            match find(&after_values, name) {
                None => change.removed.push(name.clone()),
                Some(new) if new != *old => change.changed.push((name.clone(), old.clone(), new)),
                Some(_) => {}
            }
        }
        for (name, new) in &after_values {
            if find(&before_values, name).is_none() {
                change.added.push((name.clone(), new.clone()));
            }
        }
        let before_files = crate::dict_writer::case_file_names(self, unit);
        let after_files = crate::dict_writer::case_file_names(&after, unit);
        if let (Some(before), Some(after)) = (before_files, after_files) {
            change.files_removed = before
                .iter()
                .filter(|f| !after.contains(f))
                .cloned()
                .collect();
            change.files_added = after
                .iter()
                .filter(|f| !before.contains(f))
                .cloned()
                .collect();
            change.files_known = true;
        }
        change
    }

    /// PHY-13: changes the solver family (and the Physics answers with it), giving the settings
    /// the new family adds their declared defaults. Settings both families share are kept.
    pub fn apply_family_change(&mut self, to: SolverFamily, _chord_m: Option<f64>) {
        self.solver_family = Some(to);
        self.physics = Some(to.physics_answers());
        // Only what the new family adds is filled in; the viscosity, length scale and every
        // other value the user typed stay as they are.
        let family = self.family();
        self.apply_les_defaults();
        if family.uses_gravity() && self.gravity_text.trim().is_empty() {
            self.gravity_text = DEFAULT_GRAVITY_TEXT.to_string();
        }
        if family.is_reacting() {
            if self.fuel_mass_fraction_text.trim().is_empty() {
                self.fuel_mass_fraction_text = DEFAULT_FUEL_MASS_FRACTION_TEXT.to_string();
            }
            if self.ignition_temperature_text.trim().is_empty() {
                self.ignition_temperature_text = DEFAULT_IGNITION_TEMPERATURE_TEXT.to_string();
            }
        }
        if family.is_compressible() {
            if self.freestream_temperature_text.trim().is_empty() {
                self.freestream_temperature_text = ISA_SEA_LEVEL_TEMPERATURE_TEXT.to_string();
            }
            if self.freestream_pressure_text.trim().is_empty() {
                self.freestream_pressure_text =
                    significant_text(self.unit_system.from_si(Quantity::Pressure, 101_325.0));
            }
        }
    }

    /// PHY-13: `history_field_values` limited to the settings the current family shows: a laminar
    /// family has no turbulence inputs, a transient one no iteration count, residual targets,
    /// relaxation factors or SIMPLEC, a steady one no time controls, a free-surface or reacting one no
    /// viscosity (it uses its own fluid).
    pub fn applicable_history_values(&self) -> Vec<(String, String)> {
        let family = self.family();
        // not-ui-text-block: compared with history field names
        let turbulence = [
            "Turbulence intensity (%)",
            "Turbulence length scale (m)",
            "Residual target turbulence",
            "Relaxation factor turbulence",
            TURBULENCE_MODEL_FIELD,
            WALL_TREATMENT_FIELD,
        ];
        // not-ui-text-block: compared with history field names
        let steady_only = [
            "Number of iterations",
            "Residual target p",
            "Residual target U",
            "Residual target turbulence",
            "Relaxation factor p",
            "Relaxation factor U",
            "Relaxation factor turbulence",
            SIMPLEC_FIELD,
        ];
        self.history_field_values()
            .into_iter()
            .filter(|(name, _)| {
                // PHY-03: an LES case has an SGS model, not a RANS model or wall treatment, and
                // asks for the turbulence intensity and length scale only when it uses them.
                let les_hidden = family.is_les()
                    && (name == TURBULENCE_MODEL_FIELD
                        || name == WALL_TREATMENT_FIELD
                        || (name == "Turbulence intensity (%)"
                            && !self.uses_turbulence_intensity())
                        || (name == "Turbulence length scale (m)"
                            && !self.uses_turbulence_length_scale()));
                !les_hidden
                    && !(family.is_laminar() && turbulence.contains(&name.as_str()))
                    && !(family.is_transient() && steady_only.contains(&name.as_str()))
                    && !(family.has_fixed_fluid() && name == "Kinematic viscosity (m^2/s)")
            })
            .collect()
    }

    /// Every user-editable field as (change-history field name, value), in on-screen order:
    /// each non-constraint patch's role, the inflow/fluid values (raw text as typed), the
    /// turbulence model, and the three schemes.
    pub fn history_field_values(&self) -> Vec<(String, String)> {
        let mut values: Vec<(String, String)> = self
            .patch_roles
            .iter()
            .filter(|p| p.constraint_type().is_none())
            .map(|p| {
                (
                    patch_role_field(&p.patch_name),
                    p.role
                        .map(|r| r.label())
                        .unwrap_or(UNASSIGNED_ROLE)
                        .to_string(),
                )
            })
            .collect();
        // PHY-14: each patch's chosen condition types.
        for p in self
            .patch_roles
            .iter()
            .filter(|p| p.constraint_type().is_none())
        {
            for field in BoundaryField::ALL {
                values.push((
                    patch_condition_field(field, &p.patch_name),
                    p.chosen_condition(field)
                        .map_or(DEFAULT_CONDITION, FieldCondition::keyword)
                        .to_string(),
                ));
            }
        }
        for (id, name) in &HISTORY_FIELDS[..PHYSICAL_HISTORY_FIELDS] {
            values.push((name.to_string(), self.field_text(*id).to_string()));
        }
        values.push((
            FORCE_MONITORING_FIELD.to_string(),
            if self.force_monitoring {
                FORCE_MONITORING_ON
            } else {
                FORCE_MONITORING_OFF
            }
            .to_string(),
        ));
        values.push((
            FORCE_AXES_FOLLOW_FIELD.to_string(),
            if self.force_axes_follow_inflow() {
                FORCE_MONITORING_ON
            } else {
                FORCE_MONITORING_OFF
            }
            .to_string(),
        ));
        for (id, name) in &HISTORY_FIELDS[PHYSICAL_HISTORY_FIELDS..SCHEME_HISTORY_FIELDS_START] {
            values.push((name.to_string(), self.field_text(*id).to_string()));
        }
        values.push((
            TURBULENCE_MODEL_FIELD.to_string(),
            self.schemes.turbulence_model.name().to_string(),
        ));
        values.push((
            WALL_TREATMENT_FIELD.to_string(),
            self.wall_treatment.history_value().to_string(),
        ));
        values.push((
            crate::linear_solvers::LINEAR_SOLVERS_FIELD.to_string(),
            self.linear_solvers.history_value().to_string(),
        ));
        values.push((
            crate::initial_conditions::INITIAL_CONDITIONS_FIELD.to_string(),
            self.initial_condition.history_value().to_string(),
        ));
        if let Some(name) = self.map_source_name() {
            values.push((
                crate::initial_conditions::MAP_SOURCE_FIELD.to_string(),
                name,
            ));
        }
        for (id, name) in
            &HISTORY_FIELDS[SCHEME_HISTORY_FIELDS_START..SOLVER_CONTROL_HISTORY_FIELDS_START]
        {
            values.push((name.to_string(), self.field_text(*id).to_string()));
        }
        for (id, name) in &HISTORY_FIELDS[SOLVER_CONTROL_HISTORY_FIELDS_START..] {
            values.push((name.to_string(), self.field_text(*id).to_string()));
        }
        values.push((
            SIMPLEC_FIELD.to_string(),
            if self.controls.simplec {
                FORCE_MONITORING_ON
            } else {
                FORCE_MONITORING_OFF
            }
            .to_string(),
        ));
        if self.family().is_transient() {
            for (id, name) in &TRANSIENT_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
            values.push((
                ADJUST_TIME_STEP_FIELD.to_string(),
                if self.controls.adjust_time_step {
                    FORCE_MONITORING_ON
                } else {
                    FORCE_MONITORING_OFF
                }
                .to_string(),
            ));
            values.push((
                TIME_SCHEME_FIELD.to_string(),
                self.controls.time_scheme.label().to_string(),
            ));
        }
        if self.family().is_scale_resolving() {
            for (id, name) in &LES_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        if self.family().is_des() {
            for (id, name) in &DES_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        // PHY-04: the DES variant, recorded while it is not the default or the family is DES.
        if self.family().is_des() || !self.des.is_default() {
            values.push((
                crate::les::DES_VARIANT_FIELD.to_string(),
                self.des.variant.label().to_string(),
            ));
        }
        // PHY-03: the SGS model and filter width are recorded for an LES case (or when they were
        // changed), the inflow choice for an LES or DES case, so a replay of an older history
        // changes nothing.
        let les_default = crate::les::LesSettings::default();
        if self.family().is_les()
            || self.les.sgs_model != les_default.sgs_model
            || self.les.delta != les_default.delta
        {
            values.push((
                crate::les::SGS_MODEL_FIELD.to_string(),
                self.les.sgs_model.name().to_string(),
            ));
            values.push((
                crate::les::LES_DELTA_FIELD.to_string(),
                self.les.delta.name().to_string(),
            ));
        }
        if self.family().is_scale_resolving() || self.les.inflow != les_default.inflow {
            values.push((
                crate::les::INFLOW_GENERATION_FIELD.to_string(),
                self.les.inflow.label().to_string(),
            ));
        }
        if self.family().is_compressible() {
            for (id, name) in &THERMO_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        if self.family().uses_gravity() {
            for (id, name) in &BUOYANT_HISTORY_FIELDS {
                if *id == FieldId::WallTemperature && !self.family().is_buoyant() {
                    continue;
                }
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        if self.has_wall_thermal_choice() {
            values.push((
                WALL_THERMAL_FIELD.to_string(),
                self.wall_thermal.label().to_string(),
            ));
            for (id, name) in &WALL_THERMAL_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        if self.family().is_reacting() {
            for (id, name) in &REACTING_HISTORY_FIELDS {
                values.push((name.to_string(), self.field_text(*id).to_string()));
            }
        }
        for (i, name) in FUNCTION_OBJECT_FIELDS.iter().enumerate() {
            values.push((
                name.to_string(),
                if self.function_objects.flag(i) {
                    FORCE_MONITORING_ON
                } else {
                    FORCE_MONITORING_OFF
                }
                .to_string(),
            ));
        }
        for (path, text) in &self.raw_overrides {
            values.push((raw_edit_field(path), raw_edit_summary(text)));
        }
        values
    }

    /// The patch an inflow value is applied to: the first patch whose role is Inlet or
    /// Freestream, if any.
    pub fn inflow_patch(&self) -> Option<&str> {
        self.patch_roles
            .iter()
            .find(|p| matches!(p.role, Some(PatchRole::Inlet | PatchRole::Freestream)))
            .map(|p| p.patch_name.as_str())
    }

    /// Sets one field by its change-history name (the inverse of `history_field_values`).
    /// `Ok(true)` once applied; `Ok(false)` when `field` is not a wizard field (an edit some
    /// other screen owns); `Err` naming the problem when it is a wizard field but `value`
    /// cannot be applied (an unknown role/model, or a patch this mesh does not have) — never
    /// silently skipped or defaulted.
    pub fn apply_history_field(&mut self, field: &str, value: &str) -> Result<bool, String> {
        if let Some((id, _)) = HISTORY_FIELDS.iter().find(|(_, name)| *name == field) {
            *self.field_text_mut(*id) = value.to_string();
            return Ok(true);
        }
        if let Some((id, _)) = TRANSIENT_HISTORY_FIELDS
            .iter()
            .chain(THERMO_HISTORY_FIELDS.iter())
            .chain(BUOYANT_HISTORY_FIELDS.iter())
            .chain(WALL_THERMAL_HISTORY_FIELDS.iter())
            .chain(REACTING_HISTORY_FIELDS.iter())
            .chain(LES_HISTORY_FIELDS.iter())
            .chain(DES_HISTORY_FIELDS.iter())
            .find(|(_, name)| *name == field)
        {
            *self.field_text_mut(*id) = value.to_string();
            return Ok(true);
        }
        if field == crate::les::DES_VARIANT_FIELD {
            self.des.variant = crate::les::DesVariant::from_label(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_a_des_variant_this",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == crate::les::SGS_MODEL_FIELD {
            self.les.sgs_model = crate::les::SgsModel::from_name(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_an_sgs_model_this",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == crate::les::LES_DELTA_FIELD {
            self.les.delta = crate::les::LesDelta::from_name(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_an_les_filter_width",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == crate::les::INFLOW_GENERATION_FIELD {
            self.les.inflow = crate::les::InflowGeneration::from_label(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_an_inflow_turbulence_choice",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == TIME_SCHEME_FIELD {
            self.controls.time_scheme = TimeScheme::from_history_value(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_a_time_scheme_this",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == ADJUST_TIME_STEP_FIELD {
            self.controls.adjust_time_step = match value {
                FORCE_MONITORING_ON => true,
                FORCE_MONITORING_OFF => false,
                _ => {
                    return Err(ui_text::tr!(
                        "case_writer.wizard_state.is_not_an_adjustable_time_step",
                        value = value
                    ))
                }
            };
            return Ok(true);
        }
        if let Some((id, _)) = LEGACY_REFERENCE_FIELDS
            .iter()
            .find(|(_, name)| *name == field)
        {
            *self.field_text_mut(*id) = value.to_string();
            self.reference_lengths_in_project_unit = false;
            return Ok(true);
        }
        if field == FORCE_MONITORING_FIELD {
            self.force_monitoring = match value {
                FORCE_MONITORING_ON => true,
                FORCE_MONITORING_OFF => false,
                _ => {
                    return Err(ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_force_monitoring_choice",
                        value = value
                    ))
                }
            };
            return Ok(true);
        }
        if field == FORCE_AXES_FOLLOW_FIELD {
            self.force_axes_typed = match value {
                FORCE_MONITORING_ON => false,
                FORCE_MONITORING_OFF => true,
                _ => {
                    return Err(ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_force_axes_choice",
                        value = value
                    ))
                }
            };
            return Ok(true);
        }
        if let Some(i) = FUNCTION_OBJECT_FIELDS.iter().position(|n| *n == field) {
            *self.function_objects.flag_mut(i) = match value {
                FORCE_MONITORING_ON => true,
                FORCE_MONITORING_OFF => false,
                _ => {
                    return Err(ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_function_object_choice",
                        value = value
                    ))
                }
            };
            return Ok(true);
        }
        if field == SIMPLEC_FIELD {
            self.controls.simplec = match value {
                FORCE_MONITORING_ON => true,
                FORCE_MONITORING_OFF => false,
                _ => {
                    return Err(ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_simplec_choice_expected",
                        value = value
                    ))
                }
            };
            return Ok(true);
        }
        if field == crate::linear_solvers::LINEAR_SOLVERS_FIELD {
            self.linear_solvers = crate::linear_solvers::LinearSolverPreset::from_history_value(
                value,
            )
            .ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_a_linear_solver_preset",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == crate::initial_conditions::MAP_SOURCE_FIELD {
            // Only the folder's name is recorded, so only the case chosen now can be kept.
            return if self.map_source_name().as_deref() == Some(value) {
                Ok(true)
            } else {
                Err(ui_text::tr!(
                    "case_writer.wizard_state.the_previous_case_cannot_be_chosen",
                    value = value
                ))
            };
        }
        if field == crate::initial_conditions::INITIAL_CONDITIONS_FIELD {
            self.initial_condition =
                crate::initial_conditions::InitialCondition::from_history_value(value).ok_or_else(
                    || {
                        ui_text::tr!(
                            "case_writer.wizard_state.is_not_an_initial_condition_this",
                            value = value
                        )
                    },
                )?;
            return Ok(true);
        }
        if field == WALL_TREATMENT_FIELD {
            self.wall_treatment = WallTreatment::from_history_value(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_a_wall_treatment_this",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if field == WALL_THERMAL_FIELD {
            self.wall_thermal = crate::wall_thermal::WallThermalKind::from_label(value)
                .ok_or_else(|| {
                    ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_wall_thermal_condition",
                        value = value
                    )
                })?;
            return Ok(true);
        }
        if field == TURBULENCE_MODEL_FIELD {
            self.schemes.turbulence_model = TurbulenceModel::from_name(value).ok_or_else(|| {
                ui_text::tr!(
                    "case_writer.wizard_state.is_not_a_turbulence_model_this",
                    value = value
                )
            })?;
            return Ok(true);
        }
        if let Some(patch) = field
            .strip_prefix("Patch role (")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let role = if value == UNASSIGNED_ROLE {
                None
            } else {
                Some(PatchRole::from_label(value).ok_or_else(|| {
                    ui_text::tr!(
                        "case_writer.wizard_state.is_not_a_patch_role",
                        value = value
                    )
                })?)
            };
            let assignment = self
                .patch_roles
                .iter_mut()
                .find(|p| p.patch_name == patch)
                .ok_or_else(|| {
                    ui_text::tr!(
                        "case_writer.wizard_state.the_mesh_has_no_patch",
                        patch = patch
                    )
                })?;
            assignment.role = role;
            return Ok(true);
        }
        for condition_field in BoundaryField::ALL {
            // not-ui-text: change-history field name
            let prefix = format!("{} condition (", condition_field.file());
            if let Some(patch) = field
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(')'))
            {
                let condition = if value == DEFAULT_CONDITION {
                    None
                } else {
                    Some(FieldCondition::from_keyword(value).ok_or_else(|| {
                        ui_text::tr!(
                            "case_writer.wizard_state.is_not_a_boundary_condition_type",
                            value = value
                        )
                    })?)
                };
                let assignment = self
                    .patch_roles
                    .iter_mut()
                    .find(|p| p.patch_name == patch)
                    .ok_or_else(|| {
                        ui_text::tr!(
                            "case_writer.wizard_state.the_mesh_has_no_patch",
                            patch = patch
                        )
                    })?;
                *assignment.chosen_condition_mut(condition_field) = condition;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The raw text of a wizard text field, as typed.
    pub fn field_text(&self, id: FieldId) -> &str {
        match id {
            FieldId::InletVelocity => &self.inlet_velocity_text,
            FieldId::TurbulenceIntensity => &self.turbulence_intensity_text,
            FieldId::TurbulenceLengthScale => &self.turbulence_length_scale_text,
            FieldId::KinematicViscosity => &self.kinematic_viscosity_text,
            FieldId::ReferenceLength => &self.reference_length_text,
            FieldId::ReferenceArea => &self.reference_area_text,
            FieldId::MomentCentreX => &self.moment_centre_text[0],
            FieldId::MomentCentreY => &self.moment_centre_text[1],
            FieldId::MomentCentreZ => &self.moment_centre_text[2],
            FieldId::FreestreamDensity => &self.freestream_density_text,
            FieldId::DragDirection => &self.drag_direction_text,
            FieldId::LiftDirection => &self.lift_direction_text,
            FieldId::ReferencePressure => &self.reference_pressure_text,
            FieldId::DivScheme => &self.schemes.div_scheme,
            FieldId::GradScheme => &self.schemes.grad_scheme,
            FieldId::LaplacianScheme => &self.schemes.laplacian_scheme,
            FieldId::AngleOfAttack => &self.controls.angle_of_attack_text,
            FieldId::Sideslip => &self.controls.sideslip_text,
            FieldId::Iterations => &self.controls.iterations_text,
            FieldId::ResidualTargetP => &self.controls.residual_p_text,
            FieldId::ResidualTargetU => &self.controls.residual_u_text,
            FieldId::ResidualTargetTurbulence => &self.controls.residual_turbulence_text,
            FieldId::RelaxationP => &self.controls.relaxation_p_text,
            FieldId::RelaxationU => &self.controls.relaxation_u_text,
            FieldId::RelaxationTurbulence => &self.controls.relaxation_turbulence_text,
            FieldId::ProbeLocations => &self.function_objects.probe_locations_text,
            FieldId::EndTime => &self.controls.end_time_text,
            FieldId::TimeStep => &self.controls.time_step_text,
            FieldId::MaxCourant => &self.controls.max_courant_text,
            FieldId::WriteInterval => &self.controls.write_interval_text,
            FieldId::FreestreamTemperature => &self.freestream_temperature_text,
            FieldId::FreestreamPressure => &self.freestream_pressure_text,
            FieldId::Gravity => &self.gravity_text,
            FieldId::WallTemperature => &self.wall_temperature_text,
            FieldId::WallEmissivity => &self.wall_emissivity_text,
            FieldId::SurroundingsTemperature => &self.surroundings_temperature_text,
            FieldId::FuelMassFraction => &self.fuel_mass_fraction_text,
            FieldId::IgnitionTemperature => &self.ignition_temperature_text,
            FieldId::AveragingStart => &self.les.averaging_start_text,
            FieldId::SeparatedCellSize => &self.des.separated_cell_size_text,
            FieldId::ShearLayerThickness => &self.des.shear_layer_thickness_text,
        }
    }

    /// The raw text of a wizard text field, for editing.
    pub fn field_text_mut(&mut self, id: FieldId) -> &mut String {
        match id {
            FieldId::InletVelocity => &mut self.inlet_velocity_text,
            FieldId::TurbulenceIntensity => &mut self.turbulence_intensity_text,
            FieldId::TurbulenceLengthScale => &mut self.turbulence_length_scale_text,
            FieldId::KinematicViscosity => &mut self.kinematic_viscosity_text,
            FieldId::ReferenceLength => &mut self.reference_length_text,
            FieldId::ReferenceArea => &mut self.reference_area_text,
            FieldId::MomentCentreX => &mut self.moment_centre_text[0],
            FieldId::MomentCentreY => &mut self.moment_centre_text[1],
            FieldId::MomentCentreZ => &mut self.moment_centre_text[2],
            FieldId::FreestreamDensity => &mut self.freestream_density_text,
            FieldId::DragDirection => &mut self.drag_direction_text,
            FieldId::LiftDirection => &mut self.lift_direction_text,
            FieldId::ReferencePressure => &mut self.reference_pressure_text,
            FieldId::DivScheme => &mut self.schemes.div_scheme,
            FieldId::GradScheme => &mut self.schemes.grad_scheme,
            FieldId::LaplacianScheme => &mut self.schemes.laplacian_scheme,
            FieldId::AngleOfAttack => &mut self.controls.angle_of_attack_text,
            FieldId::Sideslip => &mut self.controls.sideslip_text,
            FieldId::Iterations => &mut self.controls.iterations_text,
            FieldId::ResidualTargetP => &mut self.controls.residual_p_text,
            FieldId::ResidualTargetU => &mut self.controls.residual_u_text,
            FieldId::ResidualTargetTurbulence => &mut self.controls.residual_turbulence_text,
            FieldId::RelaxationP => &mut self.controls.relaxation_p_text,
            FieldId::RelaxationU => &mut self.controls.relaxation_u_text,
            FieldId::RelaxationTurbulence => &mut self.controls.relaxation_turbulence_text,
            FieldId::ProbeLocations => &mut self.function_objects.probe_locations_text,
            FieldId::EndTime => &mut self.controls.end_time_text,
            FieldId::TimeStep => &mut self.controls.time_step_text,
            FieldId::MaxCourant => &mut self.controls.max_courant_text,
            FieldId::WriteInterval => &mut self.controls.write_interval_text,
            FieldId::FreestreamTemperature => &mut self.freestream_temperature_text,
            FieldId::FreestreamPressure => &mut self.freestream_pressure_text,
            FieldId::Gravity => &mut self.gravity_text,
            FieldId::WallTemperature => &mut self.wall_temperature_text,
            FieldId::WallEmissivity => &mut self.wall_emissivity_text,
            FieldId::SurroundingsTemperature => &mut self.surroundings_temperature_text,
            FieldId::FuelMassFraction => &mut self.fuel_mass_fraction_text,
            FieldId::IgnitionTemperature => &mut self.ignition_temperature_text,
            FieldId::AveragingStart => &mut self.les.averaging_start_text,
            FieldId::SeparatedCellSize => &mut self.des.separated_cell_size_text,
            FieldId::ShearLayerThickness => &mut self.des.shear_layer_thickness_text,
        }
    }
}

#[cfg(test)]
mod history_field_tests {
    use super::*;

    /// Every value `history_field_values` reports applies back onto a fresh copy exactly.
    #[test]
    fn test_history_field_values_round_trip_through_apply() {
        let mut state = WizardState::default();
        state.seed_patch_roles(&[
            MeshPatch {
                name: "inlet".into(),
                patch_type: Some("patch".into()),
            },
            MeshPatch {
                name: "frontAndBack".into(),
                patch_type: Some("empty".into()),
            },
        ]);
        state.patch_roles[0].role = Some(PatchRole::Inlet);
        state.inlet_velocity_text = "20".into();
        state.schemes.turbulence_model = TurbulenceModel::KOmegaSst;
        state.schemes.div_scheme = "Gauss linearUpwind grad(U)".into();

        let values = state.history_field_values();
        assert!(values.contains(&("Patch role (inlet)".to_string(), "Inlet".to_string())));
        assert!(
            !values.iter().any(|(f, _)| f == "Patch role (frontAndBack)"),
            "a constraint patch has no editable role"
        );
        let mut copy = WizardState::default();
        copy.seed_patch_roles(&[
            MeshPatch {
                name: "inlet".into(),
                patch_type: Some("patch".into()),
            },
            MeshPatch {
                name: "frontAndBack".into(),
                patch_type: Some("empty".into()),
            },
        ]);
        for (field, value) in &values {
            assert_eq!(copy.apply_history_field(field, value), Ok(true), "{field}");
        }
        assert_eq!(copy, state);
        assert_eq!(state.inflow_patch(), Some("inlet"));
    }

    /// Unknown values for a wizard field are explicit errors; another screen's field is not
    /// the wizard's to apply.
    #[test]
    fn test_apply_history_field_rejects_unknown_values() {
        let mut state = WizardState::default();
        assert!(state
            .apply_history_field(TURBULENCE_MODEL_FIELD, "laminar")
            .is_err());
        assert_eq!(
            state.apply_history_field("Patch role (wing)", "Inlet"),
            Err("the mesh has no patch 'wing'".to_string())
        );
        assert_eq!(state.apply_history_field("Core count", "4"), Ok(false));
        assert!(depends_on_inflow_patch("Inlet velocity (m/s)"));
        assert!(!depends_on_inflow_patch("Kinematic viscosity (m^2/s)"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mesh_patches(names: &[(&str, &str)]) -> Vec<MeshPatch> {
        names
            .iter()
            .map(|(n, t)| MeshPatch {
                name: n.to_string(),
                patch_type: Some(t.to_string()),
            })
            .collect()
    }

    fn filled() -> WizardState {
        let mut state = WizardState::default();
        state.seed_patch_roles(&mesh_patches(&[("inlet", "patch")]));
        state.patch_roles[0].role = Some(PatchRole::Inlet);
        state.inlet_velocity_text = "20".into();
        state.turbulence_intensity_text = "5".into();
        state.turbulence_length_scale_text = "0.01".into();
        state.kinematic_viscosity_text = "1.5e-5".into();
        state
    }

    /// ADV-13: a compressible family at Mach 0.1 (34 m/s at 288.15 K) warns and offers the
    /// incompressible family with the same time treatment; taking it switches the family and
    /// the physics answer. Mach 0.3 and above, or an incompressible family, gives no warning.
    #[test]
    fn test_adv_13_low_mach_warning_offers_an_incompressible_solver() {
        let mut state = filled();
        state.solver_family = Some(SolverFamily::SteadyCompressibleRans);
        state.physics = Some(crate::physics::PhysicsChoice {
            physics: crate::physics::PhysicsType::Compressible,
            time: crate::physics::TimeTreatment::Steady,
            turbulence: crate::physics::TurbulenceApproach::Rans,
        });
        state.freestream_temperature_text = "288.15".into();
        state.freestream_pressure_text = "101325".into();
        let a = state.thermo_inputs().unwrap().unwrap().speed_of_sound();
        state.inlet_velocity_text = format!("{}", 0.1 * a);
        let warning = state.low_mach_warning().expect("Mach 0.1 must warn");
        assert!((warning.mach - 0.1).abs() < 1e-9);
        assert_eq!(warning.offer, SolverFamily::SteadyIncompressibleRans);
        assert!(
            warning.message.contains("Mach 0.100"),
            "{}",
            warning.message
        );
        assert!(warning
            .message
            .contains("simpleFoam solves the same flow faster"));
        state.inlet_velocity_text = format!("{}", 0.3 * a);
        assert_eq!(state.low_mach_warning(), None);
        state.inlet_velocity_text = format!("{}", 0.1 * a);
        state.solver_family = Some(SolverFamily::TransientCompressibleRans);
        assert_eq!(
            state.low_mach_warning().unwrap().offer,
            SolverFamily::TransientIncompressibleRans
        );
        state.switch_to_incompressible();
        assert_eq!(state.family(), SolverFamily::TransientIncompressibleRans);
        assert_eq!(
            state.physics.unwrap().physics,
            crate::physics::PhysicsType::Incompressible
        );
        assert_eq!(state.low_mach_warning(), None);
        assert!(state.patch_role_errors().is_empty());
    }

    /// TOR-03-uvQrkP0: an unassigned patch role is named exactly — patch and field.
    #[test]
    fn test_tor_03_uvqrkp0_missing_patch_role_names_patch_and_field() {
        let mut state = WizardState::default();
        state.seed_patch_roles(&mesh_patches(&[
            ("inlet", "patch"),
            ("outlet", "patch"),
            ("walls", "wall"),
        ]));
        state.patch_roles[1].role = Some(PatchRole::Outlet);
        state.patch_roles[2].role = Some(PatchRole::Wall);

        let errors = state.patch_role_errors();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].location, ErrorLocation::Patch("inlet".into()));
        assert_eq!(
            errors[0].message,
            "Patch 'inlet' is missing a required field: Role. Choose Inlet, Outlet, Wall, or \
             Freestream."
        );
    }

    /// Constraint patches (`empty`, …) take no role; Wall on a non-wall mesh patch is rejected;
    /// an invalid OpenFOAM word is rejected before any dict is written.
    #[test]
    fn test_patch_role_rules_for_constraint_wall_and_invalid_names() {
        let mut state = WizardState::default();
        state.seed_patch_roles(&mesh_patches(&[
            ("frontAndBack", "empty"),
            ("domain", "patch"),
            ("bad;name", "wall"),
        ]));
        state.patch_roles[1].role = Some(PatchRole::Wall);
        state.patch_roles[2].role = Some(PatchRole::Wall);
        let errors = state.patch_role_errors();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert_eq!(errors[0].location, ErrorLocation::Patch("domain".into()));
        assert!(errors[0].message.contains("cannot use the Wall role"));
        assert!(errors[1].message.contains("not a valid OpenFOAM name"));
    }

    /// TOR-03-tJKl1WO: the exact required-field message for inlet velocity.
    #[test]
    fn test_tor_03_tjkl1wo_inlet_velocity_required_message() {
        let mut state = filled();
        state.inlet_velocity_text.clear();
        let errors = state.boundary_condition_errors(Some(LengthUnit::Metre));
        assert_eq!(errors.len(), 1);
        assert_eq!(
            errors[0].location,
            ErrorLocation::Field(FieldId::InletVelocity)
        );
        assert_eq!(
            errors[0].message,
            "Inlet velocity is required. Enter a value in m/s."
        );
    }

    /// No silent defaults: negative, zero, NaN, inf, non-numeric, and out-of-range values are
    /// each an explicit error naming the problem and the fix.
    #[test]
    fn test_physical_inputs_reject_invalid_values() {
        for (text, expected) in [
            (
                "abc",
                "Inlet velocity must be a number. Enter a number in m/s, e.g. 10.",
            ),
            (
                "NaN",
                "Inlet velocity must be a number. Enter a number in m/s, e.g. 10.",
            ),
            (
                "inf",
                "Inlet velocity must be a number. Enter a number in m/s, e.g. 10.",
            ),
            (
                "-3",
                "Inlet velocity must be greater than 0. Enter a positive value in m/s, e.g. 10.",
            ),
            (
                "0",
                "Inlet velocity must be greater than 0. Enter a positive value in m/s, e.g. 10.",
            ),
        ] {
            let mut state = filled();
            state.inlet_velocity_text = text.into();
            let errors = state.boundary_condition_errors(Some(LengthUnit::Metre));
            assert_eq!(errors.len(), 1, "{text}");
            assert_eq!(errors[0].message, expected, "{text}");
        }

        let mut state = filled();
        state.turbulence_intensity_text = "150".into();
        assert_eq!(
            state.boundary_condition_errors(Some(LengthUnit::Metre))[0].message,
            "Turbulence intensity must be at most 100 %. Enter a value between 0 and 100, e.g. 5."
        );

        let mut state = filled();
        state.kinematic_viscosity_text.clear();
        state.turbulence_length_scale_text.clear();
        let errors = state.boundary_condition_errors(Some(LengthUnit::Metre));
        assert_eq!(errors.len(), 2);
        assert_eq!(
            errors[0].message,
            "Turbulence length scale is required. Enter a value in m."
        );
        assert_eq!(
            errors[1].message,
            "Kinematic viscosity is required. Enter a value in m^2/s."
        );

        let inputs = filled().physical_inputs().expect("valid");
        assert_eq!(inputs.inlet_velocity_mps, 20.0);
        assert_eq!(inputs.kinematic_viscosity_m2ps, 1.5e-5);
    }

    /// TOR-03-sQ3UyPe: `all_errors` reports an earlier step's problem even while later fields
    /// are individually valid.
    #[test]
    fn test_all_errors_includes_earlier_step_problem() {
        let mut state = filled();
        state.patch_roles[0].role = None;
        assert!(!state.all_errors(Some(LengthUnit::Metre)).is_empty());
        state.patch_roles[0].role = Some(PatchRole::Inlet);
        assert!(state.all_errors(Some(LengthUnit::Metre)).is_empty());
    }

    /// Scheme text is written verbatim into fvSchemes, so dict syntax is rejected.
    #[test]
    fn test_scheme_text_with_dict_syntax_is_rejected() {
        let mut state = filled();
        state.schemes.div_scheme = "Gauss upwind; }".into();
        let errors = state.numerics_errors();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].location, ErrorLocation::Field(FieldId::DivScheme));
    }

    /// TOR-03-IKDRVS2: the default schemes are a fixed, named set.
    #[test]
    fn test_scheme_defaults_are_fixed() {
        let defaults = SchemeDefaults::default();
        assert_eq!(defaults.turbulence_model.name(), "kEpsilon");
        assert_eq!(defaults.div_scheme, "Gauss upwind");
    }

    // ---- Force and moment references (Epic KkBQccl) -----------------------------------------

    const MM: Option<LengthUnit> = Some(LengthUnit::Millimetre);

    /// `filled()` plus a Wall patch "wing" (the force function objects' patch).
    fn with_wing() -> WizardState {
        let mut state = filled();
        state.seed_patch_roles(&mesh_patches(&[("inlet", "patch"), ("wing", "wall")]));
        state.patch_roles[0].role = Some(PatchRole::Inlet);
        state.patch_roles[1].role = Some(PatchRole::Wall);
        state
    }

    /// `with_wing()` with monitoring on and every reference valid (millimetre project).
    fn monitored() -> WizardState {
        WizardState {
            force_monitoring: true,
            moment_centre_text: ["250".into(), "0".into(), "50".into()],
            freestream_density_text: "1.225".into(),
            reference_length_text: "1000".into(),
            reference_area_text: "200000".into(),
            drag_direction_text: "(1, 0, 0)".into(),
            force_axes_typed: true,
            lift_direction_text: "(0, 0, 1)".into(),
            ..with_wing()
        }
    }

    fn messages_for(state: &WizardState, id: FieldId) -> Vec<String> {
        state
            .boundary_condition_errors(MM)
            .into_iter()
            .filter(|e| e.location == ErrorLocation::Field(id))
            .map(|e| e.message)
            .collect()
    }

    /// TOR-03-U7VCOFp: monitoring starts off, and while it is off none of its inputs is
    /// required — a case with a Wall patch and only the physical inputs set is valid.
    #[test]
    fn test_tor_03_u7vcofp_monitoring_off_requires_nothing() {
        let state = with_wing();
        assert!(!state.force_monitoring, "off until the user switches it on");
        assert!(
            state.all_errors(MM).is_empty(),
            "{:?}",
            state.all_errors(MM)
        );
        assert_eq!(state.force_references(MM), Ok(None));
    }

    /// TOR-03-N4s1gMg: with monitoring on, every input starts empty (nothing prefilled — not even
    /// from the chord), each is required, and the message names the problem and the project's
    /// unit; errors come in on-screen order.
    #[test]
    fn test_tor_03_n4s1gmg_monitoring_on_requires_every_input_with_unit_in_message() {
        let mut fresh = WizardState::default();
        fresh.prefill_declared_defaults(Some(1.0));
        assert!(fresh.reference_length_text.is_empty(), "no chord prefill");
        assert!(fresh.reference_area_text.is_empty());
        assert!(fresh.moment_centre_text.iter().all(String::is_empty));
        assert!(fresh.freestream_density_text.is_empty());
        assert!(fresh.drag_direction_text.is_empty() && fresh.lift_direction_text.is_empty());

        let state = WizardState {
            force_monitoring: true,
            force_axes_typed: true,
            ..with_wing()
        };
        let errors = state.boundary_condition_errors(MM);
        let locations: Vec<_> = errors.iter().map(|e| e.location.clone()).collect();
        assert_eq!(
            locations,
            [
                FieldId::MomentCentreX,
                FieldId::MomentCentreY,
                FieldId::MomentCentreZ,
                FieldId::FreestreamDensity,
                FieldId::ReferenceLength,
                FieldId::ReferenceArea,
                FieldId::DragDirection,
                FieldId::LiftDirection,
            ]
            .map(ErrorLocation::Field)
        );

        let mut z_only = monitored();
        z_only.moment_centre_text[2].clear();
        let errors = z_only.boundary_condition_errors(MM);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].location,
            ErrorLocation::Field(FieldId::MomentCentreZ)
        );
        assert_eq!(
            errors[0].message,
            "Moment centre Z is required. Enter a value in mm."
        );
        assert!(!z_only.all_errors(MM).is_empty(), "Solve stays disabled");
        assert_eq!(
            messages_for(
                &WizardState {
                    reference_area_text: String::new(),
                    ..monitored()
                },
                FieldId::ReferenceArea
            ),
            ["Reference area is required. Enter a value in mm^2."]
        );
    }

    /// TOR-03-Wd0rSt2: a freestream density of 0 (or below) is refused with the exact message.
    #[test]
    fn test_tor_03_wd0rst2_density_must_be_positive() {
        for text in ["0", "-1.2"] {
            let state = WizardState {
                freestream_density_text: text.into(),
                ..monitored()
            };
            assert_eq!(
                messages_for(&state, FieldId::FreestreamDensity),
                ["Freestream density must be greater than 0. Enter a value in kg/m^3."],
                "{text}"
            );
            assert!(!state.all_errors(MM).is_empty());
        }
        assert!(monitored().all_errors(MM).is_empty());
    }

    /// TOR-03-hwXMIep: a zero lift direction and a zero drag direction are refused with their
    /// exact messages; 1e-8 long (above the 1e-9 floor) is accepted.
    #[test]
    fn test_tor_03_hwxmiep_zero_drag_and_lift_refused_1e_8_accepted() {
        let zero_lift = WizardState {
            lift_direction_text: "(0, 0, 0)".into(),
            ..monitored()
        };
        assert_eq!(
            messages_for(&zero_lift, FieldId::LiftDirection),
            ["Lift direction cannot be zero. Enter a direction at 90 degrees to the drag direction."]
        );
        let tiny_lift = WizardState {
            lift_direction_text: "(0, 0, 0.00000001)".into(),
            ..monitored()
        };
        assert!(
            tiny_lift.all_errors(MM).is_empty(),
            "{:?}",
            tiny_lift.all_errors(MM)
        );

        let zero_drag = WizardState {
            lift_direction_text: "(0, 0, 0.00000001)".into(),
            drag_direction_text: "(0, 0, 0)".into(),
            force_axes_typed: true,
            ..monitored()
        };
        assert_eq!(
            messages_for(&zero_drag, FieldId::DragDirection),
            ["Drag direction cannot be zero. Enter the direction of the freestream flow."]
        );
        let tiny_drag = WizardState {
            lift_direction_text: "(0, 0, 0.00000001)".into(),
            drag_direction_text: "(0.00000001, 0, 0)".into(),
            force_axes_typed: true,
            ..monitored()
        };
        assert!(
            tiny_drag.all_errors(MM).is_empty(),
            "{:?}",
            tiny_drag.all_errors(MM)
        );
    }

    /// TOR-03-96e74mF: with drag (1, 0, 0), a lift direction of (0.5, 0, 1) (unit dot product
    /// 0.447) is refused with the exact message; (0.0000005, 0, 1) (dot product 5e-7 ≤ 1e-6) is
    /// accepted.
    #[test]
    fn test_tor_03_96e74mf_perpendicularity_boundary() {
        let skewed = WizardState {
            lift_direction_text: "(0.5, 0, 1)".into(),
            ..monitored()
        };
        assert_eq!(
            messages_for(&skewed, FieldId::LiftDirection),
            ["Lift direction must be perpendicular to the drag direction. Enter a direction at 90 degrees to it."]
        );
        let nearly = WizardState {
            lift_direction_text: "(0.0000005, 0, 1)".into(),
            ..monitored()
        };
        assert!(
            nearly.all_errors(MM).is_empty(),
            "{:?}",
            nearly.all_errors(MM)
        );
    }

    /// TOR-03-vR41Xtr / TOR-03-M4puXO2 / TOR-03-PgMEjaV: the references in SI — the moment
    /// centre and lRef through the project's length table, Aref through it twice, unit
    /// directions, and pitch = lift × drag.
    #[test]
    fn test_force_references_in_si() {
        let refs = WizardState {
            drag_direction_text: "2 0 0".into(),
            force_axes_typed: true,
            ..monitored()
        }
        .force_references(MM)
        .unwrap()
        .unwrap();
        assert_eq!(refs.moment_centre_m, [0.25, 0.0, 0.05]);
        assert_eq!(refs.l_ref_m, 1.0);
        assert_eq!(refs.a_ref_m2, 0.2);
        assert_eq!(refs.rho_inf, 1.225);
        assert_eq!(refs.drag_dir, [1.0, 0.0, 0.0]);
        assert_eq!(refs.lift_dir, [0.0, 0.0, 1.0]);
        assert_eq!(refs.pitch_axis, [0.0, 1.0, 0.0]);
    }

    /// Monitoring on with no Wall patch, or with no project unit, is refused with the problem
    /// and the next action — never a silent default.
    #[test]
    fn test_monitoring_needs_a_wall_patch_and_a_project_unit() {
        let mut no_wall = monitored();
        no_wall.patch_roles[1].role = Some(PatchRole::Outlet);
        let errors = no_wall.boundary_condition_errors(MM);
        assert!(errors
            .iter()
            .any(|e| e.location == ErrorLocation::ForceMonitoring
                && e.message.contains("needs a Wall patch")));
        let errors = monitored().boundary_condition_errors(None);
        assert!(errors
            .iter()
            .any(|e| e.location == ErrorLocation::ForceMonitoring
                && e.message.contains("no length unit")
                && e.message.contains("New Project")));
    }

    #[test]
    fn test_parse_vector_forms() {
        for text in ["1, 2, 3", "(1, 2, 3)", "(1 2 3)", " 1 2 3 "] {
            assert_eq!(parse_vector(text), Some([1.0, 2.0, 3.0]), "{text}");
        }
        for text in [
            "",
            "1, 2",
            "1, 2, 3, 4",
            "(a, 0, 0)",
            "(inf, 0, 0)",
            "(NaN 0 0)",
        ] {
            assert_eq!(parse_vector(text), None, "{text}");
        }
        let state = WizardState {
            drag_direction_text: "1, 0".into(),
            force_axes_typed: true,
            ..monitored()
        };
        assert_eq!(
            messages_for(&state, FieldId::DragDirection),
            ["Drag direction must be three numbers (x, y, z). Enter it like (1, 0, 0)."]
        );
    }

    /// A project file from before Epic KkBQccl (metre references, no marker) is migrated once:
    /// metres → the project's unit, and monitoring stays on for a case that had references.
    #[test]
    fn test_legacy_reference_units_migrate_once() {
        let mut legacy = WizardState {
            reference_length_text: "0.3".into(),
            reference_area_text: "0.12".into(),
            ..with_wing()
        };
        assert!(!legacy.reference_lengths_in_project_unit);
        legacy.migrate_legacy_reference_units(LengthUnit::Millimetre);
        assert_eq!(legacy.reference_length_text, "300");
        assert_eq!(legacy.reference_area_text, "120000");
        assert!(
            !legacy.force_monitoring,
            "TOR-03-U7VCOFp: monitoring stays off until the user switches it on"
        );
        assert!(legacy.reference_lengths_in_project_unit);
        legacy.migrate_legacy_reference_units(LengthUnit::Millimetre);
        assert_eq!(
            legacy.reference_length_text, "300",
            "a no-op the second time"
        );
    }

    /// A direction whose length overflows to infinity is refused with a named error, never
    /// turned into (0, 0, 0).
    #[test]
    fn test_direction_with_infinite_length_is_refused() {
        let state = WizardState {
            drag_direction_text: "(1e300, 1e300, 0)".into(),
            force_axes_typed: true,
            ..monitored()
        };
        assert_eq!(
            messages_for(&state, FieldId::DragDirection),
            ["Drag direction is too large to scale to unit length. Enter smaller numbers, e.g. (1, 0, 0)."]
        );
    }

    /// The monitoring choice and the new fields round-trip through the change history; a legacy
    /// "Reference length (m)" entry re-applies as metres to be migrated.
    #[test]
    fn test_force_reference_history_round_trip_and_legacy_names() {
        let state = monitored();
        let mut copy = with_wing();
        for (field, value) in state.history_field_values() {
            assert_eq!(
                copy.apply_history_field(&field, &value),
                Ok(true),
                "{field}"
            );
        }
        assert_eq!(copy.force_monitoring, state.force_monitoring);
        assert_eq!(copy.moment_centre_text, state.moment_centre_text);
        assert_eq!(copy.lift_direction_text, state.lift_direction_text);
        assert!(copy
            .apply_history_field(FORCE_MONITORING_FIELD, "Maybe")
            .is_err());

        let mut legacy = WizardState {
            reference_lengths_in_project_unit: true,
            ..with_wing()
        };
        assert_eq!(
            legacy.apply_history_field("Reference length (m)", "0.3"),
            Ok(true)
        );
        assert!(!legacy.reference_lengths_in_project_unit);
        legacy.migrate_legacy_reference_units(LengthUnit::Millimetre);
        assert_eq!(legacy.reference_length_text, "300");
    }

    /// BAS-09: switching to Imperial converts every typed SI value in place, labels follow the
    /// system, and the values reach OpenFOAM in SI within 0.001 percent.
    #[test]
    fn test_bas_09_switching_units_converts_values_and_writes_si() {
        let mut state = filled();
        state.freestream_density_text = "1.225".into();
        state.reference_pressure_text = "101325".into();
        let before = state.physical_inputs().expect("valid SI inputs");
        state.set_unit_system(UnitSystem::Imperial);
        assert_eq!(state.unit_of(FieldId::InletVelocity), Some("ft/s"));
        assert_eq!(state.unit_of(FieldId::TurbulenceIntensity), None);
        let ft_s: f64 = state.inlet_velocity_text.parse().unwrap();
        assert!((ft_s - 65.616_797_9).abs() / 65.616_797_9 < 1e-5, "{ft_s}");
        let psi: f64 = state.reference_pressure_text.parse().unwrap();
        assert!((psi - 14.695_95).abs() / 14.695_95 < 1e-5, "{psi}");
        let after = state.physical_inputs().expect("valid Imperial inputs");
        let close = |a: f64, b: f64| ((a - b) / b).abs() * 100.0 < 0.001;
        assert!(close(after.inlet_velocity_mps, before.inlet_velocity_mps));
        assert!(close(
            after.kinematic_viscosity_m2ps,
            before.kinematic_viscosity_m2ps
        ));
        assert!(close(
            after.turbulence_length_scale_m,
            before.turbulence_length_scale_m
        ));
        assert!(close(
            parse_density(&state.freestream_density_text, state.unit_system).unwrap(),
            1.225
        ));
        assert!(close(
            parse_reference_pressure(&state.reference_pressure_text, state.unit_system).unwrap(),
            101_325.0
        ));
        state.set_unit_system(UnitSystem::Si);
        let back: f64 = state.inlet_velocity_text.parse().unwrap();
        assert!(close(back, 20.0));
    }

    /// BAS-09: an error in Imperial names the Imperial unit, and the declared default is shown
    /// converted.
    #[test]
    fn test_bas_09_errors_and_defaults_follow_the_unit_system() {
        let mut state = filled();
        state.set_unit_system(UnitSystem::Imperial);
        state.inlet_velocity_text = "fast".into();
        let errors = state.physical_inputs().unwrap_err();
        assert!(errors[0].message.contains("ft/s"), "{}", errors[0].message);
        state.prefill_declared_defaults(Some(1.0));
        let nu: f64 = state.kinematic_viscosity_text.parse().unwrap();
        assert!((nu - 1.5e-5 * 10.763_910_4).abs() / nu < 1e-3, "{nu}");
    }

    #[test]
    fn phy_18_each_preset_round_trips_and_robust_is_the_default() {
        let family = SolverFamily::SteadyIncompressibleRans;
        assert_eq!(
            SchemeDefaults::default().preset(family),
            Some(SchemePreset::Robust)
        );
        for preset in SchemePreset::ALL {
            let mut s = SchemeDefaults {
                turbulence_model: TurbulenceModel::KOmegaSst,
                ..SchemeDefaults::default()
            };
            s.apply_preset(preset, family);
            assert_eq!(s.preset(family), Some(preset));
            assert_eq!(s.turbulence_model, TurbulenceModel::KOmegaSst);
            let state = WizardState {
                schemes: s.clone(),
                ..WizardState::default()
            };
            assert!(state.numerics_errors().is_empty(), "{preset:?}");
        }
        let mut s = SchemeDefaults::default();
        s.apply_preset(SchemePreset::Balanced, family);
        s.div_scheme = "bounded  Gauss   linearUpwind grad(U) ".into();
        assert_eq!(s.preset(family), Some(SchemePreset::Balanced));
        s.div_scheme = "Gauss vanLeer".into();
        assert_eq!(s.preset(family), None);
    }

    /// PHY-13: the preview of a family change lists exactly the settings that go away and the
    /// ones that come, leaves the case untouched (so cancelling changes nothing), and applying
    /// it changes the family, the Physics answers and the added defaults only.
    #[test]
    fn test_phy_13_family_change_lists_removed_and_added_settings_and_cancel_changes_nothing() {
        let mut state = filled();
        state.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
        state.physics = Some(SolverFamily::SteadyIncompressibleRans.physics_answers());
        let before = state.clone();

        // RANS to laminar: the turbulence inputs go, nothing is added.
        let to_laminar =
            state.family_change_preview(SolverFamily::TransientIncompressibleLaminar, None, None);
        assert_eq!(state, before, "a preview never changes the case");
        for gone in [
            "Turbulence intensity (%)",
            "Turbulence length scale (m)",
            "Number of iterations",
        ] {
            assert!(
                to_laminar.removed.iter().any(|n| n == gone),
                "{gone}: {to_laminar:?}"
            );
        }
        for new in ["End time (s)", "Time step (s)"] {
            assert!(
                to_laminar.added.iter().any(|(n, _)| n == new),
                "{new}: {to_laminar:?}"
            );
        }

        // Steady to compressible: the gas inputs come with their declared defaults.
        let to_gas = state.family_change_preview(SolverFamily::SteadyCompressibleRans, None, None);
        assert!(to_gas
            .added
            .iter()
            .any(|(n, v)| n == "Freestream temperature (K)" && v == "288.15"));
        assert!(to_gas.removed.is_empty(), "{to_gas:?}");

        // Applying is the preview's after-state; the shared values stay.
        let mut applied = state.clone();
        applied.apply_family_change(SolverFamily::SteadyCompressibleRans, None);
        assert_eq!(applied.family(), SolverFamily::SteadyCompressibleRans);
        assert_eq!(
            applied.physics,
            Some(SolverFamily::SteadyCompressibleRans.physics_answers())
        );
        assert_eq!(applied.inlet_velocity_text, "20");
        let listed: Vec<&str> = to_gas.added.iter().map(|(n, _)| n.as_str()).collect();
        let now: Vec<(String, String)> = applied.applicable_history_values();
        let was: Vec<(String, String)> = state.applicable_history_values();
        for (name, _) in &now {
            assert_eq!(
                !was.iter().any(|(n, _)| n == name),
                listed.contains(&name.as_str()),
                "{name}"
            );
        }
    }

    /// PHY-13 / PHY-03: changing RANS to LES lists what goes (the RANS model, wall treatment,
    /// iteration count, residual targets, relaxation), what comes (the SGS model, filter width,
    /// inflow turbulence, averaging start, time controls) and which of the turbulence inputs are
    /// no longer asked for; cancelling (not applying) leaves the case as it was; applying sets
    /// the LES defaults (Courant 0.5, second-order time) and leaves the averaging start blank.
    #[test]
    fn test_phy_13_rans_to_les_lists_every_removed_and_added_setting() {
        let mut state = filled();
        state.solver_family = Some(SolverFamily::SteadyIncompressibleRans);
        state.physics = Some(SolverFamily::SteadyIncompressibleRans.physics_answers());
        // A Courant target above 1 is not an LES one: the change starts it at 0.5.
        state.controls.max_courant_text = "5".into();
        let before = state.clone();
        let change =
            state.family_change_preview(SolverFamily::TransientIncompressibleLes, None, None);
        // Cancel: the preview changed nothing.
        assert_eq!(state, before);
        for gone in [
            "Number of iterations",
            "Residual target p",
            "Residual target U",
            "Relaxation factor p",
            "Relaxation factor U",
            "SIMPLEC",
            TURBULENCE_MODEL_FIELD,
            WALL_TREATMENT_FIELD,
            // With the default WALE model and no inflow fluctuations, neither is used.
            "Turbulence intensity (%)",
            "Turbulence length scale (m)",
        ] {
            assert!(
                change.removed.iter().any(|n| n == gone),
                "{gone} should be removed: {change:?}"
            );
        }
        for new in [
            "End time (s)",
            "Time step (s)",
            "Maximum Courant number",
            "Time scheme",
            crate::les::AVERAGING_START_FIELD,
            crate::les::SGS_MODEL_FIELD,
            crate::les::LES_DELTA_FIELD,
            crate::les::INFLOW_GENERATION_FIELD,
        ] {
            assert!(
                change.added.iter().any(|(n, _)| n == new),
                "{new} should be added: {change:?}"
            );
        }
        // Apply: the defaults, and no averaging start chosen for the user.
        let mut applied = state.clone();
        applied.apply_family_change(SolverFamily::TransientIncompressibleLes, None);
        assert_eq!(applied.family(), SolverFamily::TransientIncompressibleLes);
        assert_eq!(applied.controls.time_scheme, TimeScheme::Backward);
        assert_eq!(applied.controls.max_courant_text, "0.5");
        assert!(applied.les.averaging_start_text.is_empty());
        assert!(applied
            .les_errors()
            .iter()
            .any(|e| e.message.contains("Averaging start time is required")));
        // Applying changes exactly what the preview listed.
        let listed: Vec<&str> = change.added.iter().map(|(n, _)| n.as_str()).collect();
        let now = applied.applicable_history_values();
        let was = state.applicable_history_values();
        for (name, _) in &now {
            assert_eq!(
                !was.iter().any(|(n, _)| n == name),
                listed.contains(&name.as_str()),
                "{name}"
            );
        }
        for (name, _) in &was {
            assert_eq!(
                !now.iter().any(|(n, _)| n == name),
                change.removed.contains(name),
                "{name}"
            );
        }
        // The LES choices round-trip through the change history.
        applied.les.sgs_model = crate::les::SgsModel::DynamicKEqn;
        applied.les.delta = crate::les::LesDelta::VanDriest;
        applied.les.inflow = crate::les::InflowGeneration::RandomFluctuations;
        applied.les.averaging_start_text = "0.2".into();
        let mut copy = applied.clone();
        copy.les = crate::les::LesSettings::default();
        for (field, value) in applied.history_field_values() {
            assert_eq!(
                copy.apply_history_field(&field, &value),
                Ok(true),
                "{field}"
            );
        }
        assert_eq!(copy.les, applied.les);
    }
}
