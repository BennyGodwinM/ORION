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
    ($($name:ident($ty:ty) { $($variant:pat => $text:expr,)+ })+) => {
        $(pub(crate) fn $name(value: $ty) -> &'static str {
            match value { $($variant => $text,)+ }
        })+
    };
}

hints! {
    pulse_outlet(PulseOutlet) {
        PulseOutlet::NonReflecting => ui_text::tr!("option_hints.lets_pressure_waves_leave_through_the"),
        PulseOutlet::FixedPressure => ui_text::tr!("option_hints.holds_the_outlet_pressure_so_waves"),
        PulseOutlet::Supersonic => ui_text::tr!("option_hints.copies_the_flow_out_for_a"),
    }
    gas(GasChoice) {
        GasChoice::Polynomial => ui_text::tr!("option_hints.air_properties_from_a_polynomial_fit"),
        GasChoice::SutherlandFitted => ui_text::tr!("option_hints.sutherland_viscosity_fitted_to_air_up"),
        GasChoice::Sutherland => ui_text::tr!("option_hints.sutherland_viscosity_with_the_constants"),
        GasChoice::Constant => ui_text::tr!("option_hints.air_properties_that_do_not_change"),
    }
    template(Template) {
        Template::Abl => ui_text::tr!("option_hints.write_a_case_with_a_wind"),
        Template::Porous => ui_text::tr!("option_hints.write_a_case_with_a_porous"),
        Template::HeatedPlate => ui_text::tr!("option_hints.write_a_case_that_solves_heat"),
        Template::Pulse => ui_text::tr!("option_hints.write_a_case_that_sends_a"),
        Template::Venturi => ui_text::tr!("option_hints.write_a_case_of_a_venturi"),
        Template::Gas => ui_text::tr!("option_hints.write_the_property_file_for_hot"),
    }
    patch_role(PatchRole) {
        PatchRole::Inlet => ui_text::tr!("option_hints.flow_enters_the_domain_through_this"),
        PatchRole::Outlet => ui_text::tr!("option_hints.flow_leaves_the_domain_through_this"),
        PatchRole::Wall => ui_text::tr!("option_hints.a_solid_surface_the_flow_cannot"),
        PatchRole::Freestream => ui_text::tr!("option_hints.a_far_boundary_that_carries_the"),
    }
    field_condition(FieldCondition) {
        FieldCondition::FixedValue => ui_text::tr!("option_hints.holds_the_field_at_a_value"),
        FieldCondition::ZeroGradient => ui_text::tr!("option_hints.copies_the_field_from_the_cells"),
        FieldCondition::NoSlip => ui_text::tr!("option_hints.the_fluid_sticks_to_the_surface"),
        FieldCondition::Slip => ui_text::tr!("option_hints.the_fluid_slides_along_the_surface"),
        FieldCondition::PressureInletOutletVelocity => ui_text::tr!("option_hints.sets_the_velocity_from_the_pressure"),
        FieldCondition::FreestreamVelocity => ui_text::tr!("option_hints.takes_the_free_stream_velocity_where"),
        FieldCondition::FreestreamPressure => ui_text::tr!("option_hints.takes_the_free_stream_pressure_where"),
        FieldCondition::TotalPressure => ui_text::tr!("option_hints.holds_the_total_pressure_of_the"),
        FieldCondition::MovingGround => ui_text::tr!("option_hints.a_wall_that_moves_with_the"),
    }
    turbulence_model(TurbulenceModel) {
        TurbulenceModel::KEpsilon => ui_text::tr!("option_hints.two_equation_model_for_attached_flow"),
        TurbulenceModel::KOmegaSst => ui_text::tr!("option_hints.two_equation_model_for_flow_with"),
        TurbulenceModel::SpalartAllmaras => ui_text::tr!("option_hints.one_equation_model_made_for_external"),
    }
    wall_treatment(WallTreatment) {
        WallTreatment::WallFunctions => ui_text::tr!("option_hints.model_the_layer_at_the_wall"),
        WallTreatment::ResolveWall => ui_text::tr!("option_hints.resolve_the_layer_at_the_wall"),
    }
    atmosphere(AtmosphereModel) {
        AtmosphereModel::Standard => ui_text::tr!("option_hints.use_the_1976_us_standard_atmosphere"),
        AtmosphereModel::Hot => ui_text::tr!("option_hints.use_the_hot_day_of_mil"),
        AtmosphereModel::Cold => ui_text::tr!("option_hints.use_the_cold_day_of_mil"),
        AtmosphereModel::Tropical => ui_text::tr!("option_hints.use_the_afgl_tropical_atmosphere"),
        AtmosphereModel::Polar => ui_text::tr!("option_hints.use_the_afgl_subarctic_winter_atmosphere"),
    }
    speed_input(SpeedInput) {
        SpeedInput::Velocity => ui_text::tr!("option_hints.type_the_flight_speed_as_a"),
        SpeedInput::Mach => ui_text::tr!("option_hints.type_the_flight_speed_as_a_2"),
        SpeedInput::Reynolds => ui_text::tr!("option_hints.type_a_reynolds_number_and_get"),
    }
    scheme_preset(SchemePreset) {
        SchemePreset::Robust => ui_text::tr!("option_hints.first_order_schemes_that_converge_more"),
        SchemePreset::Balanced => ui_text::tr!("option_hints.second_order_schemes_with_limiting"),
        SchemePreset::Accurate => ui_text::tr!("option_hints.least_limited_schemes_which_need_a"),
    }
    time_scheme(TimeScheme) {
        TimeScheme::Euler => ui_text::tr!("option_hints.step_in_time_with_first_order"),
        TimeScheme::Backward => ui_text::tr!("option_hints.step_in_time_with_second_order"),
        TimeScheme::CrankNicolson => ui_text::tr!("option_hints.second_order_blended_for_stability"),
    }
    linear_solvers(LinearSolverPreset) {
        LinearSolverPreset::Standard => ui_text::tr!("option_hints.multigrid_for_pressure_and_smoothers_for"),
        LinearSolverPreset::Krylov => ui_text::tr!("option_hints.conjugate_gradient_solvers_which_help_on"),
        LinearSolverPreset::Tight => ui_text::tr!("option_hints.solve_each_equation_further_at_each"),
    }
    initial_condition(InitialCondition) {
        InitialCondition::Uniform => ui_text::tr!("option_hints.start_every_cell_from_the_inflow"),
        InitialCondition::PotentialFlow => ui_text::tr!("option_hints.start_from_a_potential_flow_solution"),
        InitialCondition::MapFromPrevious => ui_text::tr!("option_hints.start_from_the_fields_of_a"),
    }
    wall_thermal(WallThermalKind) {
        WallThermalKind::Adiabatic => ui_text::tr!("option_hints.no_heat_crosses_the_walls"),
        WallThermalKind::Isothermal => ui_text::tr!("option_hints.the_walls_are_held_at_a"),
        WallThermalKind::RadiativeEquilibrium => ui_text::tr!("option_hints.walls_radiate_away_the_heat_they"),
    }
    sgs_model(SgsModel) {
        SgsModel::Smagorinsky => ui_text::tr!("option_hints.the_simplest_sub_grid_model_with"),
        SgsModel::Wale => ui_text::tr!("option_hints.a_sub_grid_model_that_behaves"),
        SgsModel::KEqn => ui_text::tr!("option_hints.solves_one_equation_for_the_sub"),
        SgsModel::DynamicKEqn => ui_text::tr!("option_hints.the_one_equation_model_with_constants"),
    }
    les_delta(LesDelta) {
        LesDelta::CubeRootVol => ui_text::tr!("option_hints.take_the_filter_width_from_the"),
        LesDelta::VanDriest => ui_text::tr!("option_hints.also_shrink_the_filter_width_near"),
    }
    inflow(InflowGeneration) {
        InflowGeneration::None => ui_text::tr!("option_hints.the_inlet_holds_the_mean_flow"),
        InflowGeneration::RandomFluctuations => ui_text::tr!("option_hints.the_inlet_adds_random_fluctuations_to"),
    }
    des_variant(DesVariant) {
        DesVariant::Des => ui_text::tr!("option_hints.the_original_detached_eddy_model"),
        DesVariant::Ddes => ui_text::tr!("option_hints.delays_the_switch_so_the_boundary"),
        DesVariant::Iddes => ui_text::tr!("option_hints.the_improved_delayed_variant_for_wall"),
    }
    physics_type(PhysicsType) {
        PhysicsType::Incompressible => ui_text::tr!("option_hints.flow_with_a_constant_density"),
        PhysicsType::Compressible => ui_text::tr!("option_hints.flow_whose_density_changes_with_pressure"),
        PhysicsType::Hypersonic => ui_text::tr!("option_hints.very_fast_flow_with_strong_shocks"),
        PhysicsType::Multiphase => ui_text::tr!("option_hints.liquid_and_gas_with_a_free"),
        PhysicsType::HeatTransfer => ui_text::tr!("option_hints.flow_where_buoyancy_from_heating_matters"),
        PhysicsType::Combustion => ui_text::tr!("option_hints.flow_where_fuel_burns"),
        PhysicsType::Particles => ui_text::tr!("option_hints.particles_or_droplets_carried_by_the"),
    }
    time_treatment(TimeTreatment) {
        TimeTreatment::Steady => ui_text::tr!("option_hints.iterate_to_one_settled_solution"),
        TimeTreatment::Transient => ui_text::tr!("option_hints.step_through_time_and_follow_changes"),
    }
    turbulence_approach(TurbulenceApproach) {
        TurbulenceApproach::Laminar => ui_text::tr!("option_hints.no_turbulence_model"),
        TurbulenceApproach::Rans => ui_text::tr!("option_hints.model_all_turbulence_and_solve_the"),
        TurbulenceApproach::Les => ui_text::tr!("option_hints.resolve_large_eddies_and_model_small"),
        TurbulenceApproach::Des => ui_text::tr!("option_hints.rans_near_walls_and_les_away"),
    }
    rate_unit(RateUnit) {
        RateUnit::Rpm => ui_text::tr!("option_hints.type_the_rotation_rate_in_revolutions"),
        RateUnit::RadPerSecond => ui_text::tr!("option_hints.type_the_rotation_rate_in_radians"),
    }
    colour_range(ColourRangeMode) {
        ColourRangeMode::Automatic => ui_text::tr!("option_hints.fit_the_colours_to_all_the"),
        ColourRangeMode::Fixed => ui_text::tr!("option_hints.keep_the_colour_limits_you_type"),
        ColourRangeMode::Latest => ui_text::tr!("option_hints.fit_the_colours_to_the_latest"),
    }
    colour_map(ColourMap) {
        ColourMap::Viridis => ui_text::tr!("option_hints.draw_values_with_colours_that_colour"),
        ColourMap::Rainbow => ui_text::tr!("option_hints.draw_values_from_blue_through_green"),
        ColourMap::CoolToWarm => ui_text::tr!("option_hints.draw_values_from_blue_to_red"),
        ColourMap::Grey => ui_text::tr!("option_hints.draw_values_in_shades_of_grey"),
        ColourMap::Heat => ui_text::tr!("option_hints.draw_values_from_dark_through_red"),
    }
    plane_normal(PlaneNormal) {
        PlaneNormal::X => ui_text::tr!("option_hints.cut_across_the_x_axis"),
        PlaneNormal::Y => ui_text::tr!("option_hints.cut_across_the_y_axis"),
        PlaneNormal::Z => ui_text::tr!("option_hints.cut_across_the_z_axis"),
        PlaneNormal::Custom => ui_text::tr!("option_hints.type_the_direction_the_cut_faces"),
    }
    pipe_shape(Shape) {
        Shape::Straight => ui_text::tr!("option_hints.work_out_a_straight_pipe"),
        Shape::Bend => ui_text::tr!("option_hints.work_out_a_pipe_with_a"),
    }
    pipe_fluid(FluidChoice) {
        FluidChoice::Water => ui_text::tr!("option_hints.use_the_properties_of_water_at"),
        FluidChoice::Air => ui_text::tr!("option_hints.use_the_properties_of_air_at"),
        FluidChoice::Custom => ui_text::tr!("option_hints.type_the_density_and_viscosity_yourself"),
        FluidChoice::PowerLaw => ui_text::tr!("option_hints.use_a_fluid_whose_viscosity_changes"),
    }
    derived_field(DerivedField) {
        DerivedField::Mach => ui_text::tr!("option_hints.work_out_the_mach_number"),
        DerivedField::TotalPressure => ui_text::tr!("option_hints.work_out_the_static_plus_dynamic"),
        DerivedField::Vorticity => ui_text::tr!("option_hints.work_out_how_fast_the_fluid"),
        DerivedField::QCriterion => ui_text::tr!("option_hints.work_out_q_which_shows_vortex"),
        DerivedField::WallShearStress => ui_text::tr!("option_hints.work_out_the_friction_on_the"),
        DerivedField::YPlus => ui_text::tr!("option_hints.work_out_the_first_cell_height"),
    }
    decomposition(DecompositionMethod) {
        DecompositionMethod::Scotch => ui_text::tr!("option_hints.split_the_mesh_automatically_for_parallel"),
        DecompositionMethod::Simple => ui_text::tr!("option_hints.split_the_mesh_into_a_grid"),
        DecompositionMethod::Hierarchical => ui_text::tr!("option_hints.split_along_x_then_y_then"),
    }
    residual_kind(ResidualKind) {
        ResidualKind::Initial => ui_text::tr!("option_hints.plot_the_residual_before_each_solve"),
        ResidualKind::Final => ui_text::tr!("option_hints.plot_the_residual_after_each_solve"),
    }
    matrix_kind(MatrixKind) {
        MatrixKind::FullFactorial => ui_text::tr!("option_hints.run_every_combination_of_the_factor"),
        MatrixKind::OneAtATime => ui_text::tr!("option_hints.change_one_factor_at_a_time"),
        MatrixKind::Explicit => ui_text::tr!("option_hints.run_only_the_cases_you_list"),
    }
    tool_shape(ToolShape) {
        ToolShape::Block => ui_text::tr!("option_hints.use_a_rectangular_block_as_the"),
        ToolShape::Cylinder => ui_text::tr!("option_hints.use_a_cylinder_as_the_tool"),
        ToolShape::Prism => ui_text::tr!("option_hints.use_a_flat_sided_prism_as"),
    }
    compare_kind(CompareKind) {
        CompareKind::Schemes => ui_text::tr!("option_hints.compare_discretization_schemes_on_the"),
        CompareKind::Turbulence => ui_text::tr!("option_hints.compare_turbulence_models_on_the_same"),
    }
    icing_envelope(IcingEnvelope) {
        IcingEnvelope::AppendixCContinuousMaximum => ui_text::tr!("option_hints.icing_in_layer_clouds_the_continuous"),
        IcingEnvelope::AppendixCIntermittentMaximum => ui_text::tr!("option_hints.icing_in_heap_clouds_the_intermittent"),
        IcingEnvelope::AppendixO => ui_text::tr!("option_hints.icing_from_large_supercooled_droplets"),
        IcingEnvelope::OutsideEnvelopes => ui_text::tr!("option_hints.a_condition_that_no_certification"),
    }
    volume_detail(VolumeDetail) {
        VolumeDetail::Draft => ui_text::tr!("option_hints.draw_the_volume_coarsely_and_quickly"),
        VolumeDetail::Standard => ui_text::tr!("option_hints.draw_the_volume_at_normal_detail"),
        VolumeDetail::Fine => ui_text::tr!("option_hints.draw_the_volume_finely_which_takes"),
    }
    units(Units) {
        Units::Millimeters => ui_text::tr!("option_hints.read_and_show_lengths_in_millimetres"),
        Units::Centimeters => ui_text::tr!("option_hints.read_and_show_lengths_in_centimetres"),
        Units::Meters => ui_text::tr!("option_hints.read_and_show_lengths_in_metres"),
        Units::Inches => ui_text::tr!("option_hints.read_and_show_lengths_in_inches"),
        Units::Feet => ui_text::tr!("option_hints.read_and_show_lengths_in_feet"),
    }
    opacity(OpacityMode) {
        OpacityMode::HighOpaque => ui_text::tr!("option_hints.show_high_values_solid_and_low"),
        OpacityMode::LowOpaque => ui_text::tr!("option_hints.show_low_values_solid_and_high"),
        OpacityMode::MiddleOpaque => ui_text::tr!("option_hints.show_middle_values_solid_and_the"),
    }
    parameter_kind(ParameterKind) {
        ParameterKind::Velocity => ui_text::tr!("option_hints.vary_the_inflow_speed"),
        ParameterKind::Mach => ui_text::tr!("option_hints.vary_the_mach_number"),
        ParameterKind::Altitude => ui_text::tr!("option_hints.vary_the_flight_altitude"),
        ParameterKind::Alpha => ui_text::tr!("option_hints.vary_the_angle_of_attack"),
        ParameterKind::Beta => ui_text::tr!("option_hints.vary_the_sideslip_angle"),
        ParameterKind::Gamma => ui_text::tr!("option_hints.vary_the_roll_angle"),
        ParameterKind::Aileron => ui_text::tr!("option_hints.vary_the_aileron_deflection"),
        ParameterKind::Flap => ui_text::tr!("option_hints.vary_the_flap_deflection"),
        ParameterKind::Elevator => ui_text::tr!("option_hints.vary_the_elevator_deflection"),
        ParameterKind::Rudder => ui_text::tr!("option_hints.vary_the_rudder_deflection"),
        ParameterKind::Gear => ui_text::tr!("option_hints.vary_the_landing_gear_deflection"),
        ParameterKind::BladePitch => ui_text::tr!("option_hints.vary_the_collective_blade_pitch"),
    }
    patch_kind(PatchKind) {
        PatchKind::Wall => ui_text::tr!("option_hints.a_solid_surface_the_flow_cannot"),
        PatchKind::Inlet => ui_text::tr!("option_hints.flow_enters_the_domain_through_this"),
        PatchKind::Outlet => ui_text::tr!("option_hints.flow_leaves_the_domain_through_this"),
        PatchKind::Symmetry => ui_text::tr!("option_hints.the_flow_mirrors_itself_across_this"),
    }
    domain_shape(DomainShape) {
        DomainShape::Box => ui_text::tr!("option_hints.put_a_box_shaped_domain_round"),
        DomainShape::Cylinder => ui_text::tr!("option_hints.put_a_cylinder_shaped_domain_round"),
        DomainShape::HalfSpace => ui_text::tr!("option_hints.model_one_half_and_mirror_it"),
    }
    priority(Priority) {
        Priority::Low => ui_text::tr!("option_hints.start_this_case_after_the_others"),
        Priority::Normal => ui_text::tr!("option_hints.start_this_case_in_its_turn"),
        Priority::High => ui_text::tr!("option_hints.start_this_case_before_the_others"),
    }
    refinement_ratio(RefinementRatio) {
        RefinementRatio::Sqrt2 => ui_text::tr!("option_hints.refine_each_mesh_by_a_factor"),
        RefinementRatio::Two => ui_text::tr!("option_hints.refine_each_mesh_by_a_factor_2"),
    }
    axis_system(AxisSystem) {
        AxisSystem::Body => ui_text::tr!("option_hints.give_forces_in_axes_fixed_to"),
        AxisSystem::Stability => ui_text::tr!("option_hints.give_forces_in_axes_turned_by"),
        AxisSystem::Wind => ui_text::tr!("option_hints.give_forces_in_axes_aligned_with"),
    }
    criterion_quantity(Quantity) {
        Quantity::Cl => ui_text::tr!("option_hints.judge_the_lift_coefficient"),
        Quantity::Cd => ui_text::tr!("option_hints.judge_the_drag_coefficient"),
        Quantity::Cm => ui_text::tr!("option_hints.judge_the_moment_coefficient"),
    }
    tolerance_unit(ToleranceUnit) {
        ToleranceUnit::PercentOfReference => ui_text::tr!("option_hints.give_the_tolerance_as_a_percent"),
        ToleranceUnit::Absolute => ui_text::tr!("option_hints.give_the_tolerance_as_a_plain"),
    }
    monitored(MonitoredQuantity) {
        MonitoredQuantity::Cl => ui_text::tr!("option_hints.stop_when_the_lift_coefficient_stops"),
        MonitoredQuantity::Cd => ui_text::tr!("option_hints.stop_when_the_drag_coefficient_stops"),
        MonitoredQuantity::Cm => ui_text::tr!("option_hints.stop_when_the_moment_coefficient_stops"),
    }
    search_kind(Kind) {
        Kind::Project => ui_text::tr!("option_hints.search_notes_on_the_project_only"),
        Kind::Case => ui_text::tr!("option_hints.search_notes_on_cases_only"),
        Kind::Run => ui_text::tr!("option_hints.search_notes_on_runs_only"),
    }
    case_template(CaseTemplate) {
        CaseTemplate::ExternalAerodynamics => ui_text::tr!("option_hints.start_with_a_case_of_flow"),
        CaseTemplate::InternalFlow => ui_text::tr!("option_hints.start_with_a_case_of_flow_2"),
        CaseTemplate::IcingPreparation => ui_text::tr!("option_hints.start_with_a_case_round_a"),
    }
}
