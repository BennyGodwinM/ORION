//! UIX-06: the hover text of each option in the drop-down lists and choice rows, one function per
//! kind of option. Every match names all variants, so a new variant cannot ship without a text.

use crate::case_templates::CaseTemplate;
use crate::compare_study::CompareKind;
use crate::project::Units;
use crate::project_search::Kind;
use crate::screens::advanced_templates::{GasChoice, PulseOutlet, Template};
use crate::screens::geometry_edit::ToolShape;
use crate::screens::pipe_flow::{FluidChoice, Shape};
use crate::screens::plot_series::ResidualKind;
use crate::screens::post_processing::volume::VolumeDetail;
use crate::screens::post_processing::{ColourRangeMode, DerivedField, PlaneNormal};
use crate::screens::rotor_fields::RateUnit;
use crate::screens::study_matrix::MatrixKind;
use crate::theme::ColourMap;
use case_writer::atmosphere::{AtmosphereModel, SpeedInput};
use case_writer::dict_writer::DecompositionMethod;
use case_writer::icing::IcingEnvelope;
use case_writer::initial_conditions::InitialCondition;
use case_writer::les::{DesVariant, InflowGeneration, LesDelta, SgsModel};
use case_writer::linear_solvers::LinearSolverPreset;
use case_writer::physics::{PhysicsType, TimeTreatment, TurbulenceApproach};
use case_writer::wall_thermal::WallThermalKind;
use case_writer::wizard_state::TimeScheme;
use case_writer::wizard_state::{
    FieldCondition, PatchRole, SchemePreset, TurbulenceModel, WallTreatment,
};
use geometry::domain::DomainShape;
use geometry::patch::PatchKind;
use numerical_trust::criteria::{Quantity, ToleranceUnit};
use numerical_trust::study::RefinementRatio;
use post_processing::axis_systems::AxisSystem;
use post_processing::volume_render::OpacityMode;
use run_control::force_coeffs::MonitoredQuantity;
use run_control::queue::Priority;
use study::ParameterKind;

/// One function per option type: `name(Type) { variant => "text", ... }`.
macro_rules! hints {
    ($($name:ident($ty:ty) { $($variant:pat => $text:literal,)+ })+) => {
        $(pub(crate) fn $name(value: $ty) -> &'static str {
            match value { $($variant => $text,)+ }
        })+
    };
}

hints! {
    pulse_outlet(PulseOutlet) {
        PulseOutlet::NonReflecting => "Lets pressure waves leave through the outlet",
        PulseOutlet::FixedPressure => "Holds the outlet pressure, so waves reflect back",
        PulseOutlet::Supersonic => "Copies the flow out, for a supersonic outlet",
    }
    gas(GasChoice) {
        GasChoice::Polynomial => "Air properties from a polynomial fit over temperature",
        GasChoice::SutherlandFitted => "Sutherland viscosity fitted to air up to 1000 K",
        GasChoice::Sutherland => "Sutherland viscosity with the constants OpenFOAM uses",
        GasChoice::Constant => "Air properties that do not change with temperature",
    }
    template(Template) {
        Template::Abl => "Write a case with a wind profile over flat ground",
        Template::Porous => "Write a case with a porous zone or screen",
        Template::HeatedPlate => "Write a case that solves heat in a plate and the air",
        Template::Pulse => "Write a case that sends a pressure pulse out of an outlet",
        Template::Venturi => "Write a case of a venturi where the liquid cavitates",
        Template::Gas => "Write the property file for hot air",
    }
    patch_role(PatchRole) {
        PatchRole::Inlet => "Flow enters the domain through this patch",
        PatchRole::Outlet => "Flow leaves the domain through this patch",
        PatchRole::Wall => "A solid surface the flow cannot cross",
        PatchRole::Freestream => "A far boundary that carries the free stream",
    }
    field_condition(FieldCondition) {
        FieldCondition::FixedValue => "Holds the field at a value you give",
        FieldCondition::ZeroGradient => "Copies the field from the cells next to the patch",
        FieldCondition::NoSlip => "The fluid sticks to the surface",
        FieldCondition::Slip => "The fluid slides along the surface without friction",
        FieldCondition::PressureInletOutletVelocity => "Sets the velocity from the pressure, in or out",
        FieldCondition::FreestreamVelocity => "Takes the free-stream velocity where flow comes in",
        FieldCondition::FreestreamPressure => "Takes the free-stream pressure where flow goes out",
        FieldCondition::TotalPressure => "Holds the total pressure of the incoming flow",
        FieldCondition::MovingGround => "A wall that moves with the free stream",
    }
    turbulence_model(TurbulenceModel) {
        TurbulenceModel::KEpsilon => "Two-equation model for attached flow away from walls",
        TurbulenceModel::KOmegaSst => "Two-equation model for flow with separation near walls",
        TurbulenceModel::SpalartAllmaras => "One-equation model made for external aerodynamics",
    }
    wall_treatment(WallTreatment) {
        WallTreatment::WallFunctions => "Model the layer at the wall, with a coarse first cell",
        WallTreatment::ResolveWall => "Resolve the layer at the wall, with a fine first cell",
    }
    atmosphere(AtmosphereModel) {
        AtmosphereModel::Standard => "Use the 1976 US standard atmosphere",
        AtmosphereModel::Hot => "Use the hot day of MIL-HDBK-310",
        AtmosphereModel::Cold => "Use the cold day of MIL-HDBK-310",
        AtmosphereModel::Tropical => "Use the AFGL tropical atmosphere",
        AtmosphereModel::Polar => "Use the AFGL subarctic winter atmosphere",
    }
    speed_input(SpeedInput) {
        SpeedInput::Velocity => "Type the flight speed as a true airspeed",
        SpeedInput::Mach => "Type the flight speed as a Mach number",
        SpeedInput::Reynolds => "Type a Reynolds number and get the speed from it",
    }
    scheme_preset(SchemePreset) {
        SchemePreset::Robust => "First-order schemes that converge more easily",
        SchemePreset::Balanced => "Second-order schemes with limiting",
        SchemePreset::Accurate => "Least limited schemes, which need a good mesh",
    }
    time_scheme(TimeScheme) {
        TimeScheme::Euler => "Step in time with first-order accuracy",
        TimeScheme::Backward => "Step in time with second-order accuracy",
        TimeScheme::CrankNicolson => "Second order, blended for stability",
    }
    linear_solvers(LinearSolverPreset) {
        LinearSolverPreset::Standard => "Multigrid for pressure and smoothers for the rest",
        LinearSolverPreset::Krylov => "Conjugate-gradient solvers, which help on difficult meshes",
        LinearSolverPreset::Tight => "Solve each equation further at each step",
    }
    initial_condition(InitialCondition) {
        InitialCondition::Uniform => "Start every cell from the inflow values",
        InitialCondition::PotentialFlow => "Start from a potential flow solution",
        InitialCondition::MapFromPrevious => "Start from the fields of a solved case",
    }
    wall_thermal(WallThermalKind) {
        WallThermalKind::Adiabatic => "No heat crosses the walls",
        WallThermalKind::Isothermal => "The walls are held at a temperature you give",
        WallThermalKind::RadiativeEquilibrium => "Walls radiate away the heat they receive",
    }
    sgs_model(SgsModel) {
        SgsModel::Smagorinsky => "The simplest sub-grid model, with one constant",
        SgsModel::Wale => "A sub-grid model that behaves well near walls",
        SgsModel::KEqn => "Solves one equation for the sub-grid energy",
        SgsModel::DynamicKEqn => "The one-equation model with constants found from the flow",
    }
    les_delta(LesDelta) {
        LesDelta::CubeRootVol => "Take the filter width from the cell volume",
        LesDelta::VanDriest => "Also shrink the filter width near walls",
    }
    inflow(InflowGeneration) {
        InflowGeneration::None => "The inlet holds the mean flow only",
        InflowGeneration::RandomFluctuations => "The inlet adds random fluctuations to the mean flow",
    }
    des_variant(DesVariant) {
        DesVariant::Des => "The original detached-eddy model",
        DesVariant::Ddes => "Delays the switch, so the boundary layer stays RANS",
        DesVariant::Iddes => "The improved delayed variant, for wall-modelled LES too",
    }
    physics_type(PhysicsType) {
        PhysicsType::Incompressible => "Flow with a constant density",
        PhysicsType::Compressible => "Flow whose density changes with pressure",
        PhysicsType::Hypersonic => "Very fast flow with strong shocks",
        PhysicsType::Multiphase => "Liquid and gas with a free surface between them",
        PhysicsType::HeatTransfer => "Flow where buoyancy from heating matters",
        PhysicsType::Combustion => "Flow where fuel burns",
        PhysicsType::Particles => "Particles or droplets carried by the flow",
    }
    time_treatment(TimeTreatment) {
        TimeTreatment::Steady => "Iterate to one settled solution",
        TimeTreatment::Transient => "Step through time and follow changes",
    }
    turbulence_approach(TurbulenceApproach) {
        TurbulenceApproach::Laminar => "No turbulence model",
        TurbulenceApproach::Rans => "Model all turbulence and solve the mean flow",
        TurbulenceApproach::Les => "Resolve large eddies and model small ones",
        TurbulenceApproach::Des => "RANS near walls and LES away from them",
    }
    rate_unit(RateUnit) {
        RateUnit::Rpm => "Type the rotation rate in revolutions per minute",
        RateUnit::RadPerSecond => "Type the rotation rate in radians per second",
    }
    colour_range(ColourRangeMode) {
        ColourRangeMode::Automatic => "Fit the colours to all the times shown",
        ColourRangeMode::Fixed => "Keep the colour limits you type",
        ColourRangeMode::Latest => "Fit the colours to the latest data",
    }
    colour_map(ColourMap) {
        ColourMap::Viridis => "Draw values with colours that colour-blind readers can tell apart",
        ColourMap::Rainbow => "Draw values from blue through green to red",
        ColourMap::CoolToWarm => "Draw values from blue to red through a pale middle",
        ColourMap::Grey => "Draw values in shades of grey",
        ColourMap::Heat => "Draw values from dark through red to yellow",
    }
    plane_normal(PlaneNormal) {
        PlaneNormal::X => "Cut across the X axis",
        PlaneNormal::Y => "Cut across the Y axis",
        PlaneNormal::Z => "Cut across the Z axis",
        PlaneNormal::Custom => "Type the direction the cut faces",
    }
    pipe_shape(Shape) {
        Shape::Straight => "Work out a straight pipe",
        Shape::Bend => "Work out a pipe with a 90 degree bend",
    }
    pipe_fluid(FluidChoice) {
        FluidChoice::Water => "Use the properties of water at 20 degrees Celsius",
        FluidChoice::Air => "Use the properties of air at sea level",
        FluidChoice::Custom => "Type the density and viscosity yourself",
        FluidChoice::PowerLaw => "Use a fluid whose viscosity changes with shear rate",
    }
    derived_field(DerivedField) {
        DerivedField::Mach => "Work out the Mach number",
        DerivedField::TotalPressure => "Work out the static plus dynamic pressure",
        DerivedField::Vorticity => "Work out how fast the fluid spins locally",
        DerivedField::QCriterion => "Work out Q, which shows vortex cores",
        DerivedField::WallShearStress => "Work out the friction on the walls",
        DerivedField::YPlus => "Work out the first cell height in wall units",
    }
    decomposition(DecompositionMethod) {
        DecompositionMethod::Scotch => "Split the mesh automatically for parallel cores",
        DecompositionMethod::Simple => "Split the mesh into a grid of parts",
        DecompositionMethod::Hierarchical => "Split along x, then y, then z",
    }
    residual_kind(ResidualKind) {
        ResidualKind::Initial => "Plot the residual before each solve",
        ResidualKind::Final => "Plot the residual after each solve",
    }
    matrix_kind(MatrixKind) {
        MatrixKind::FullFactorial => "Run every combination of the factor values",
        MatrixKind::OneAtATime => "Change one factor at a time from the base case",
        MatrixKind::Explicit => "Run only the cases you list",
    }
    tool_shape(ToolShape) {
        ToolShape::Block => "Use a rectangular block as the tool body",
        ToolShape::Cylinder => "Use a cylinder as the tool body",
        ToolShape::Prism => "Use a flat-sided prism as the tool body",
    }
    compare_kind(CompareKind) {
        CompareKind::Schemes => "Compare discretization schemes on the same mesh",
        CompareKind::Turbulence => "Compare turbulence models on the same mesh",
    }
    icing_envelope(IcingEnvelope) {
        IcingEnvelope::AppendixCContinuousMaximum => "Icing in layer clouds, the continuous maximum envelope",
        IcingEnvelope::AppendixCIntermittentMaximum => "Icing in heap clouds, the intermittent maximum envelope",
        IcingEnvelope::AppendixO => "Icing from large supercooled droplets",
        IcingEnvelope::OutsideEnvelopes => "A condition that no certification envelope covers",
    }
    volume_detail(VolumeDetail) {
        VolumeDetail::Draft => "Draw the volume coarsely and quickly",
        VolumeDetail::Standard => "Draw the volume at normal detail",
        VolumeDetail::Fine => "Draw the volume finely, which takes longer",
    }
    units(Units) {
        Units::Millimeters => "Read and show lengths in millimetres",
        Units::Centimeters => "Read and show lengths in centimetres",
        Units::Meters => "Read and show lengths in metres",
        Units::Inches => "Read and show lengths in inches",
        Units::Feet => "Read and show lengths in feet",
    }
    opacity(OpacityMode) {
        OpacityMode::HighOpaque => "Show high values solid and low values faint",
        OpacityMode::LowOpaque => "Show low values solid and high values faint",
        OpacityMode::MiddleOpaque => "Show middle values solid and the ends faint",
    }
    parameter_kind(ParameterKind) {
        ParameterKind::Velocity => "Vary the inflow speed",
        ParameterKind::Mach => "Vary the Mach number",
        ParameterKind::Altitude => "Vary the flight altitude",
        ParameterKind::Alpha => "Vary the angle of attack",
        ParameterKind::Beta => "Vary the sideslip angle",
        ParameterKind::Gamma => "Vary the roll angle",
        ParameterKind::Aileron => "Vary the aileron deflection",
        ParameterKind::Flap => "Vary the flap deflection",
        ParameterKind::Elevator => "Vary the elevator deflection",
        ParameterKind::Rudder => "Vary the rudder deflection",
        ParameterKind::Gear => "Vary the landing gear deflection",
        ParameterKind::BladePitch => "Vary the collective blade pitch",
    }
    patch_kind(PatchKind) {
        PatchKind::Wall => "A solid surface the flow cannot cross",
        PatchKind::Inlet => "Flow enters the domain through this patch",
        PatchKind::Outlet => "Flow leaves the domain through this patch",
        PatchKind::Symmetry => "The flow mirrors itself across this patch",
    }
    domain_shape(DomainShape) {
        DomainShape::Box => "Put a box-shaped domain round the model",
        DomainShape::Cylinder => "Put a cylinder-shaped domain round the model",
        DomainShape::HalfSpace => "Model one half and mirror it on a plane",
    }
    priority(Priority) {
        Priority::Low => "Start this case after the others",
        Priority::Normal => "Start this case in its turn",
        Priority::High => "Start this case before the others",
    }
    refinement_ratio(RefinementRatio) {
        RefinementRatio::Sqrt2 => "Refine each mesh by a factor of 1.41",
        RefinementRatio::Two => "Refine each mesh by a factor of 2",
    }
    axis_system(AxisSystem) {
        AxisSystem::Body => "Give forces in axes fixed to the body",
        AxisSystem::Stability => "Give forces in axes turned by the angle of attack",
        AxisSystem::Wind => "Give forces in axes aligned with the oncoming flow",
    }
    criterion_quantity(Quantity) {
        Quantity::Cl => "Judge the lift coefficient",
        Quantity::Cd => "Judge the drag coefficient",
        Quantity::Cm => "Judge the moment coefficient",
    }
    tolerance_unit(ToleranceUnit) {
        ToleranceUnit::PercentOfReference => "Give the tolerance as a percent of the reference",
        ToleranceUnit::Absolute => "Give the tolerance as a plain difference",
    }
    monitored(MonitoredQuantity) {
        MonitoredQuantity::Cl => "Stop when the lift coefficient stops changing",
        MonitoredQuantity::Cd => "Stop when the drag coefficient stops changing",
        MonitoredQuantity::Cm => "Stop when the moment coefficient stops changing",
    }
    search_kind(Kind) {
        Kind::Project => "Search notes on the project only",
        Kind::Case => "Search notes on cases only",
        Kind::Run => "Search notes on runs only",
    }
    case_template(CaseTemplate) {
        CaseTemplate::ExternalAerodynamics => "Start with a case of flow round an airfoil",
        CaseTemplate::InternalFlow => "Start with a case of flow through a pipe",
        CaseTemplate::IcingPreparation => "Start with a case round a cylinder, to prepare for icing",
    }
}
