use clap::Parser;

#[derive(Parser, Debug)]
#[command(about = ui_text::tr!("cli_args.orion_about"), long_about = ui_text::tr!("cli_args.orion_long_about"))]
#[command(
    name = "orion",
    version = concat!("v", env!("CARGO_PKG_VERSION")),
    disable_help_subcommand = true,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[arg(help = ui_text::tr!("cli_args.orion_headless_help"))]
    #[arg(long, value_name = "SCRIPT")]
    pub headless: Option<String>,
    #[arg(help = ui_text::tr!("cli_args.orion_openfoam_help"))]
    #[arg(long, value_name = "DISTRIBUTION:VERSION", requires = "headless")]
    pub openfoam: Option<String>,
    #[arg(help = ui_text::tr!("cli_args.orion_app_data_help"))]
    #[arg(
        long,
        value_name = "DIR",
        conflicts_with = "headless",
        help_heading = "Advanced/testing"
    )]
    pub app_data: Option<std::path::PathBuf>,
    // ARC-06: the execution backend is a setting; the GUI code is the same for both.
    #[arg(help = ui_text::tr!("cli_args.orion_backend_help"))]
    #[arg(
        long,
        value_enum,
        default_value_t = crate::gui::ExecutionBackend::Wsl2,
        conflicts_with = "headless",
        help_heading = "Advanced/testing"
    )]
    pub backend: crate::gui::ExecutionBackend,
}

#[derive(clap::Subcommand, Debug)]
pub enum Command {
    // TOR-04-QSCqMYm, TOR-04-UKZ58Gn, TOR-04-dOtQK8Z, TOR-01-wCJb3Tc, TOR-01-3Vko3rn, RUN-01
    #[command(long_about = ui_text::tr!("cli_args.run_script_long_about"))]
    RunScript {
        #[arg(help = ui_text::tr!("cli_args.run_script_file_help"))]
        file: String,
        #[arg(help = ui_text::tr!("cli_args.run_script_headless_help"))]
        #[arg(long)]
        headless: bool,
        // TOR-04-b7idm8a
        #[arg(help = ui_text::tr!("cli_args.run_script_openfoam_help"))]
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.run_script_stub_backend_help"))]
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        stub_backend: bool,
        #[arg(help = ui_text::tr!("cli_args.run_script_stub_installations_help"))]
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        stub_installations: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.run_script_stub_outcomes_help"))]
        #[cfg(debug_assertions)]
        #[arg(long, hide = true, requires = "stub_backend")]
        stub_outcomes: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.run_script_app_state_help"))]
        #[cfg(debug_assertions)]
        #[arg(long, hide = true)]
        app_state: Option<std::path::PathBuf>,
    },
    // PRJ-07
    #[command(long_about = ui_text::tr!("cli_args.export_case_long_about"))]
    ExportCase {
        #[arg(help = ui_text::tr!("cli_args.export_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_case_dest_help"))]
        dest: std::path::PathBuf,
    },
    // PRJ-03
    #[command(long_about = ui_text::tr!("cli_args.branch_case_long_about"))]
    BranchCase {
        #[arg(help = ui_text::tr!("cli_args.branch_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.branch_case_out_help"))]
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.branch_case_set_help"))]
        #[arg(long = "set", value_name = "NAME=VALUE")]
        set: String,
    },
    // MIL-06
    #[command(long_about = ui_text::tr!("cli_args.import_evidence_long_about"))]
    ImportEvidence {
        #[arg(help = ui_text::tr!("cli_args.import_evidence_package_help"))]
        package: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.import_evidence_dest_help"))]
        dest: std::path::PathBuf,
    },
    // MIL-14
    #[command(long_about = ui_text::tr!("cli_args.version_description_long_about"))]
    VersionDescription {
        #[arg(help = ui_text::tr!("cli_args.version_description_files_help"))]
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        #[arg(help = ui_text::tr!("cli_args.version_description_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    // VER-17
    #[command(long_about = ui_text::tr!("cli_args.rollback_long_about"))]
    Rollback {
        #[arg(help = ui_text::tr!("cli_args.rollback_install_dir_help"))]
        #[arg(long, value_name = "DIR")]
        install_dir: Option<std::path::PathBuf>,
    },
    // ORN-C-005
    #[command(long_about = ui_text::tr!("cli_args.export_polar_long_about"))]
    ExportPolar {
        #[arg(help = ui_text::tr!("cli_args.export_polar_cases_help"))]
        #[arg(required = true)]
        cases: Vec<std::path::PathBuf>,
        #[arg(help = ui_text::tr!("cli_args.export_polar_out_help"))]
        #[arg(long, value_name = "DIR")]
        out: std::path::PathBuf,
    },
    // PST-11
    #[command(long_about = ui_text::tr!("cli_args.compare_long_about"))]
    Compare {
        #[arg(help = ui_text::tr!("cli_args.compare_first_help"))]
        first: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.compare_second_help"))]
        second: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.compare_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    // PST-09, NUM-07
    #[command(long_about = ui_text::tr!("cli_args.average_long_about"))]
    Average {
        #[arg(help = ui_text::tr!("cli_args.average_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.average_from_help"))]
        #[arg(long, value_name = "TIME")]
        from: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.average_field_help"))]
        #[arg(long)]
        field: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.average_probe_help"))]
        #[arg(long, default_value_t = 0)]
        probe: usize,
        #[arg(help = ui_text::tr!("cli_args.average_component_help"))]
        #[arg(long, value_parser = ["x", "y", "z", "mag"])]
        component: Option<String>,
    },
    // PST-10
    #[command(long_about = ui_text::tr!("cli_args.spectrum_long_about"))]
    Spectrum {
        #[arg(help = ui_text::tr!("cli_args.spectrum_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.spectrum_field_help"))]
        #[arg(long, default_value = "p")]
        field: String,
        #[arg(help = ui_text::tr!("cli_args.spectrum_probe_help"))]
        #[arg(long, default_value_t = 0)]
        probe: usize,
        #[arg(help = ui_text::tr!("cli_args.spectrum_component_help"))]
        #[arg(long, value_parser = ["x", "y", "z", "mag"])]
        component: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.spectrum_from_help"))]
        #[arg(long, value_name = "TIME")]
        from: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.spectrum_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    // MSH-02
    #[command(long_about = ui_text::tr!("cli_args.o_grid_long_about"))]
    OGrid {
        #[arg(help = ui_text::tr!("cli_args.o_grid_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.o_grid_radius_help"))]
        #[arg(long)]
        radius: f64,
        #[arg(help = ui_text::tr!("cli_args.o_grid_outer_radius_help"))]
        #[arg(long)]
        outer_radius: f64,
        #[arg(help = ui_text::tr!("cli_args.o_grid_span_help"))]
        #[arg(long, default_value_t = 0.1)]
        span: f64,
        #[arg(help = ui_text::tr!("cli_args.o_grid_sectors_help"))]
        #[arg(long, default_value_t = 4)]
        sectors: usize,
        #[arg(help = ui_text::tr!("cli_args.o_grid_radial_cells_help"))]
        #[arg(long, default_value_t = 40)]
        radial_cells: u32,
        #[arg(help = ui_text::tr!("cli_args.o_grid_cells_per_sector_help"))]
        #[arg(long, default_value_t = 20)]
        cells_per_sector: u32,
        #[arg(help = ui_text::tr!("cli_args.o_grid_span_cells_help"))]
        #[arg(long, default_value_t = 1)]
        span_cells: u32,
        #[arg(help = ui_text::tr!("cli_args.o_grid_radial_grading_help"))]
        #[arg(long, default_value_t = 10.0)]
        radial_grading: f64,
        #[arg(help = ui_text::tr!("cli_args.o_grid_overwrite_help"))]
        #[arg(long)]
        overwrite: bool,
    },
    // MSH-06
    #[command(long_about = ui_text::tr!("cli_args.airfoil_grid_long_about"))]
    AirfoilGrid {
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_chord_help"))]
        #[arg(long, default_value_t = 1.0)]
        chord: f64,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_thickness_help"))]
        #[arg(long, default_value_t = 0.12)]
        thickness: f64,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_outer_radius_help"))]
        #[arg(long, default_value_t = 20.0)]
        outer_radius: f64,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_span_help"))]
        #[arg(long, default_value_t = 0.1)]
        span: f64,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_radial_cells_help"))]
        #[arg(long, default_value_t = 60)]
        radial_cells: u32,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_cells_per_sector_help"))]
        #[arg(long, default_value_t = 40)]
        cells_per_sector: u32,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_radial_grading_help"))]
        #[arg(long, default_value_t = 200.0)]
        radial_grading: f64,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_plane_help"))]
        #[arg(long, default_value = "xy", value_parser = ["xy", "xz"])]
        plane: String,
        #[arg(help = ui_text::tr!("cli_args.airfoil_grid_overwrite_help"))]
        #[arg(long)]
        overwrite: bool,
    },
    // MSH-07
    #[command(long_about = ui_text::tr!("cli_args.wedge_pipe_long_about"))]
    WedgePipe {
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_radius_help"))]
        #[arg(long)]
        radius: f64,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_length_help"))]
        #[arg(long)]
        length: f64,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_angle_help"))]
        #[arg(long, default_value_t = 2.0)]
        angle: f64,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_radial_cells_help"))]
        #[arg(long, default_value_t = 20)]
        radial_cells: u32,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_axial_cells_help"))]
        #[arg(long, default_value_t = 100)]
        axial_cells: u32,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_radial_grading_help"))]
        #[arg(long, default_value_t = 1.0)]
        radial_grading: f64,
        #[arg(help = ui_text::tr!("cli_args.wedge_pipe_overwrite_help"))]
        #[arg(long)]
        overwrite: bool,
    },
    // ADV-27, MIL-11
    #[command(long_about = ui_text::tr!("cli_args.export_loads_long_about"))]
    ExportLoads {
        #[arg(help = ui_text::tr!("cli_args.export_loads_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_loads_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        #[command(flatten)]
        loads: LoadArgs,
    },
    // ORN-C-008, ORN-C-009
    #[command(long_about = ui_text::tr!("cli_args.export_alder_long_about"))]
    ExportAlder {
        #[command(flatten)]
        loads: LoadArgs,
        #[arg(help = ui_text::tr!("cli_args.export_alder_surface_help"))]
        #[arg(long, value_name = "NAME")]
        surface: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.export_alder_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_alder_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_alder_time_help"))]
        #[arg(long, value_name = "TIME", default_value = "latest", value_parser = ["latest"])]
        time: String,
    },
    // INT-13
    #[command(long_about = ui_text::tr!("cli_args.merge_studies_long_about"))]
    MergeStudies {
        #[arg(help = ui_text::tr!("cli_args.merge_studies_first_help"))]
        first: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.merge_studies_second_help"))]
        second: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.merge_studies_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    // ADV-32, FAA-11
    DropletCase {
        #[arg(help = ui_text::tr!("cli_args.droplet_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.droplet_case_conditions_help"))]
        #[arg(long, value_name = "FILE")]
        conditions: std::path::PathBuf,
    },
    // FAA-11
    IceShape {
        #[arg(help = ui_text::tr!("cli_args.ice_shape_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.ice_shape_patch_help"))]
        #[arg(long)]
        patch: String,
        #[arg(help = ui_text::tr!("cli_args.ice_shape_ice_density_help"))]
        #[arg(long, value_name = "KG_M3", default_value_t = case_writer::ice_shape::RIME_DENSITY_KG_M3)]
        ice_density: f64,
        #[arg(help = ui_text::tr!("cli_args.ice_shape_out_help"))]
        #[arg(long, value_name = "DIR")]
        out: std::path::PathBuf,
    },
    // ADV-36
    PipeCase {
        #[arg(help = ui_text::tr!("cli_args.pipe_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_diameter_help"))]
        #[arg(long, value_name = "M")]
        diameter: f64,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_length_help"))]
        #[arg(long, value_name = "M")]
        length: f64,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_flow_rate_help"))]
        #[arg(long, value_name = "M3_S", conflicts_with = "pressure_drop")]
        flow_rate: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_pressure_drop_help"))]
        #[arg(long, value_name = "PA")]
        pressure_drop: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_fluid_help"))]
        #[arg(long, value_name = "NAME", conflicts_with_all = ["density", "viscosity"])]
        fluid: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_density_help"))]
        #[arg(long, value_name = "KG_M3", requires = "viscosity")]
        density: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_viscosity_help"))]
        #[arg(long, value_name = "PA_S", requires = "density")]
        viscosity: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_roughness_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.0)]
        roughness: f64,
        // ADV-38
        #[arg(help = ui_text::tr!("cli_args.pipe_case_power_law_consistency_help"))]
        #[arg(long, value_name = "PA_SN", requires_all = ["power_law_index", "density"], conflicts_with_all = ["fluid", "viscosity"])]
        power_law_consistency: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pipe_case_power_law_index_help"))]
        #[arg(long, value_name = "N", requires = "power_law_consistency")]
        power_law_index: Option<f64>,
        // ADV-39
        #[arg(help = ui_text::tr!("cli_args.pipe_case_developed_inlet_help"))]
        #[arg(long)]
        developed_inlet: bool,
        // ADV-35
        #[arg(help = ui_text::tr!("cli_args.pipe_case_tracer_core_help"))]
        #[arg(long, value_name = "FRACTION")]
        tracer_core: Option<f64>,
    },
    // ADV-40
    VenturiCase {
        #[arg(help = ui_text::tr!("cli_args.venturi_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_inlet_diameter_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.05)]
        inlet_diameter: f64,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_throat_diameter_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.025)]
        throat_diameter: f64,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_converging_length_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        converging_length: f64,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_diverging_length_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        diverging_length: f64,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_inlet_velocity_help"))]
        #[arg(long, value_name = "M_S", default_value_t = 4.5)]
        inlet_velocity: f64,
        #[arg(help = ui_text::tr!("cli_args.venturi_case_outlet_pressure_help"))]
        #[arg(long, value_name = "PA", default_value_t = 100000.0)]
        outlet_pressure: f64,
    },
    // ADV-03
    GasProperties {
        #[arg(help = ui_text::tr!("cli_args.gas_properties_model_help"))]
        #[arg(long, default_value = "air-polynomial")]
        model: String,
        #[arg(help = ui_text::tr!("cli_args.gas_properties_temperatures_help"))]
        #[arg(long = "temperature", value_name = "K", default_values_t = vec![300.0, 1000.0])]
        temperatures: Vec<f64>,
        #[arg(help = ui_text::tr!("cli_args.gas_properties_energy_help"))]
        #[arg(long, default_value = "enthalpy")]
        energy: String,
        #[arg(help = ui_text::tr!("cli_args.gas_properties_write_help"))]
        #[arg(long, value_name = "CASE")]
        write: Option<std::path::PathBuf>,
    },
    // PHY-08, PHY-06
    ForwardStepCase(ForwardStepArgs),
    // NUM-20
    CheckReferences {
        #[arg(help = ui_text::tr!("cli_args.check_references_phase_help"))]
        #[arg(long, value_name = "PHASE")]
        phase: Option<String>,
    },
    // MSH-20
    ShockCheck {
        #[arg(help = ui_text::tr!("cli_args.shock_check_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.shock_check_mach_help"))]
        #[arg(long)]
        mach: f64,
        #[arg(help = ui_text::tr!("cli_args.shock_check_nose_radius_help"))]
        #[arg(long, value_name = "M")]
        nose_radius: f64,
        #[arg(help = ui_text::tr!("cli_args.shock_check_body_help"))]
        #[arg(long, default_value = "cylinder")]
        body: String,
    },
    // NUM-18
    SymmetryCheck {
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_normal_help"))]
        #[arg(long, default_value = "y", value_name = "DIR")]
        normal: String,
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_point_help"))]
        #[arg(long, value_name = "X,Y,Z")]
        point: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_tolerance_help"))]
        #[arg(long, default_value_t = post_processing::symmetry_check::DEFAULT_TOLERANCE_PERCENT)]
        tolerance: f64,
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_patches_help"))]
        #[arg(long, value_delimiter = ',')]
        patches: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.symmetry_check_density_help"))]
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
    },
    // NUM-18
    PeriodicityCheck {
        #[arg(help = ui_text::tr!("cli_args.periodicity_check_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.periodicity_check_tolerance_help"))]
        #[arg(long, default_value_t = post_processing::periodicity_check::DEFAULT_TOLERANCE_PERCENT)]
        tolerance: f64,
        #[arg(help = ui_text::tr!("cli_args.periodicity_check_density_help"))]
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
    },
    // INT-09, INT-10
    ExportMesh {
        #[arg(help = ui_text::tr!("cli_args.export_mesh_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_mesh_format_help"))]
        #[arg(long, default_value = "gmsh")]
        format: String,
        #[arg(help = ui_text::tr!("cli_args.export_mesh_out_help"))]
        #[arg(long, value_name = "PATH")]
        out: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.export_mesh_results_help"))]
        #[arg(long)]
        results: bool,
        #[arg(help = ui_text::tr!("cli_args.export_mesh_time_help"))]
        #[arg(long, value_name = "NAME")]
        time: Option<String>,
    },
    // PRJ-06
    ImportCase {
        #[arg(help = ui_text::tr!("cli_args.import_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.import_case_into_help"))]
        #[arg(long, value_name = "DIR")]
        into: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.import_case_name_help"))]
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    // INT-09
    ImportMesh {
        #[arg(help = ui_text::tr!("cli_args.import_mesh_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.import_mesh_format_help"))]
        #[arg(long, default_value = "vtk")]
        format: String,
        #[arg(help = ui_text::tr!("cli_args.import_mesh_from_help"))]
        #[arg(long, value_name = "PATH")]
        from: std::path::PathBuf,
    },
    // INT-16
    RunContainer {
        #[arg(help = ui_text::tr!("cli_args.run_container_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.run_container_image_help"))]
        #[arg(long, value_name = "IMAGE", default_value = run_control::container::DEFAULT_IMAGE)]
        image: String,
        #[arg(help = ui_text::tr!("cli_args.run_container_engine_help"))]
        #[arg(long, value_name = "ENGINE", default_value = run_control::container::DEFAULT_ENGINE)]
        engine: String,
    },
    // INT-04
    RecordActions {
        #[arg(help = ui_text::tr!("cli_args.record_actions_project_dir_help"))]
        project_dir: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.record_actions_name_help"))]
        name: String,
        #[arg(help = ui_text::tr!("cli_args.record_actions_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    // INT-04
    ReplayActions {
        #[arg(help = ui_text::tr!("cli_args.replay_actions_script_help"))]
        script: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.replay_actions_project_dir_help"))]
        project_dir: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.replay_actions_name_help"))]
        name: String,
        #[arg(help = ui_text::tr!("cli_args.replay_actions_write_case_help"))]
        #[arg(long, value_name = "CASE")]
        write_case: Option<std::path::PathBuf>,
    },
    // RUN-06
    DecompositionPreview {
        #[arg(help = ui_text::tr!("cli_args.decomposition_preview_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.decomposition_preview_cores_help"))]
        #[arg(long)]
        cores: u32,
        #[arg(help = ui_text::tr!("cli_args.decomposition_preview_method_help"))]
        #[arg(long, default_value = "scotch")]
        method: String,
        #[arg(help = ui_text::tr!("cli_args.decomposition_preview_openfoam_help"))]
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    // NUM-06
    TimeStepStudy {
        #[arg(help = ui_text::tr!("cli_args.time_step_study_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_dt_help"))]
        #[arg(long, value_name = "S")]
        dt: f64,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_ratio_help"))]
        #[arg(long, default_value_t = numerical_trust::time_step_study::DEFAULT_RATIO)]
        ratio: f64,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_probe_field_help"))]
        #[arg(long, value_name = "FIELD", conflicts_with = "coefficient")]
        probe_field: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_probe_help"))]
        #[arg(long, default_value_t = 0)]
        probe: usize,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_component_help"))]
        #[arg(long)]
        component: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_coefficient_help"))]
        #[arg(long)]
        coefficient: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.time_step_study_openfoam_help"))]
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    // NUM-13, VER-03
    Validate {
        #[arg(help = ui_text::tr!("cli_args.validate_case_id_help"))]
        #[arg(value_name = "CASE_ID", conflicts_with_all = ["all", "list"])]
        case_id: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.validate_all_help"))]
        #[arg(long)]
        all: bool,
        #[arg(help = ui_text::tr!("cli_args.validate_list_help"))]
        #[arg(long, conflicts_with = "all")]
        list: bool,
        #[arg(help = ui_text::tr!("cli_args.validate_into_help"))]
        #[arg(long, value_name = "DIR")]
        into: Option<std::path::PathBuf>,
        #[arg(help = ui_text::tr!("cli_args.validate_openfoam_help"))]
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    // ADV-12
    TransonicAirfoil {
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_solver_help"))]
        #[arg(long, default_value = "density-based")]
        solver: String,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_mach_help"))]
        #[arg(long)]
        mach: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_alpha_help"))]
        #[arg(long)]
        alpha: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_transits_help"))]
        #[arg(long)]
        transits: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_sector_cells_help"))]
        #[arg(long)]
        sector_cells: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_radial_cells_help"))]
        #[arg(long)]
        radial_cells: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.transonic_airfoil_outer_radius_help"))]
        #[arg(long)]
        outer_radius: Option<f64>,
    },
    // ADV-04
    HypersonicPlate {
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_mach_help"))]
        #[arg(long)]
        mach: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_wall_temperature_help"))]
        #[arg(long, value_name = "K")]
        wall_temperature: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_transits_help"))]
        #[arg(long)]
        transits: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_plate_cells_help"))]
        #[arg(long)]
        plate_cells: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_height_cells_help"))]
        #[arg(long)]
        height_cells: Option<u32>,
        // INT-11
        #[arg(help = ui_text::tr!("cli_args.hypersonic_plate_constant_properties_help"))]
        #[arg(long)]
        constant_properties: bool,
    },
    // RUN-15
    #[command(long_about = ui_text::tr!("cli_args.gpu_options_long_about"))]
    GpuOptions {
        #[arg(help = ui_text::tr!("cli_args.gpu_options_distribution_help"))]
        #[arg(long, value_name = "NAME")]
        distribution: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.gpu_options_prefix_help"))]
        #[arg(long, value_name = "FOLDER", default_value = "/opt/openfoam2406")]
        prefix: String,
    },
    // INT-11
    Su2Case {
        #[arg(help = ui_text::tr!("cli_args.su2_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.su2_case_first_order_help"))]
        #[arg(long)]
        first_order: bool,
    },
    // INT-11
    Su2Run {
        #[arg(help = ui_text::tr!("cli_args.su2_run_case_help"))]
        case: std::path::PathBuf,
    },
    // INT-11
    Su2Compare {
        #[arg(help = ui_text::tr!("cli_args.su2_compare_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.su2_compare_limit_help"))]
        #[arg(long, value_name = "PERCENT", default_value_t = 5.0)]
        limit: f64,
    },
    // NUM-08, NUM-10
    CompareStudy {
        #[arg(help = ui_text::tr!("cli_args.compare_study_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.compare_study_setup_help"))]
        #[arg(long, value_name = "FILE")]
        setup: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.compare_study_vary_help"))]
        #[arg(long, value_name = "WHAT")]
        vary: String,
        #[arg(help = ui_text::tr!("cli_args.compare_study_length_unit_help"))]
        #[arg(long, default_value = "m")]
        length_unit: String,
        #[arg(help = ui_text::tr!("cli_args.compare_study_parallel_help"))]
        #[arg(long, default_value_t = 1)]
        parallel: usize,
        #[arg(help = ui_text::tr!("cli_args.compare_study_openfoam_help"))]
        #[arg(long, value_name = "DISTRIBUTION:VERSION")]
        openfoam: Option<String>,
    },
    // ADV-06
    WedgeShock {
        #[arg(help = ui_text::tr!("cli_args.wedge_shock_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.wedge_shock_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.wedge_shock_mach_help"))]
        #[arg(long)]
        mach: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.wedge_shock_theta_help"))]
        #[arg(long)]
        theta: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.wedge_shock_cell_help"))]
        #[arg(long)]
        cell: Option<f64>,
    },
    // ADV-01
    #[command(long_about = ui_text::tr!("cli_args.blunt_body_long_about"))]
    BluntBody {
        #[arg(help = ui_text::tr!("cli_args.blunt_body_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_gas_help"))]
        #[arg(long, default_value = "perfect")]
        gas: String,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_flux_help"))]
        #[arg(long, default_value = "kurganov")]
        flux: String,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_mach_help"))]
        #[arg(long)]
        mach: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_round_cells_help"))]
        #[arg(long)]
        round_cells: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.blunt_body_outward_cells_help"))]
        #[arg(long)]
        outward_cells: Option<u32>,
        // ADV-07
        #[arg(help = ui_text::tr!("cli_args.blunt_body_shock_fit_from_help"))]
        #[arg(long, value_name = "SOLVED_CASE")]
        shock_fit_from: Option<std::path::PathBuf>,
        // ADV-07
        #[arg(help = ui_text::tr!("cli_args.blunt_body_compare_help"))]
        #[arg(long, value_name = "REFINED_CASE", requires = "report")]
        compare: Option<std::path::PathBuf>,
    },
    // ADV-31
    #[command(about = ui_text::tr!("cli_args.pulsating_sphere_about"), long_about = ui_text::tr!("cli_args.pulsating_sphere_long_about"))]
    #[command(hide = true)]
    PulsatingSphere {
        #[arg(help = ui_text::tr!("cli_args.pulsating_sphere_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.pulsating_sphere_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.pulsating_sphere_ka_help"))]
        #[arg(long)]
        ka: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pulsating_sphere_periods_help"))]
        #[arg(long)]
        periods: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.pulsating_sphere_observer_help"))]
        #[arg(long, value_name = "RADII")]
        observer: Option<f64>,
    },
    // ADV-28
    #[command(about = ui_text::tr!("cli_args.fsi_flap_about"), long_about = ui_text::tr!("cli_args.fsi_flap_long_about"))]
    #[command(hide = true)]
    FsiFlap {
        #[arg(help = ui_text::tr!("cli_args.fsi_flap_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.fsi_flap_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.fsi_flap_end_time_help"))]
        #[arg(long, value_name = "S")]
        end_time: Option<f64>,
    },
    // ADV-26
    #[command(about = ui_text::tr!("cli_args.store_separation_about"), long_about = ui_text::tr!("cli_args.store_separation_long_about"))]
    #[command(hide = true)]
    StoreSeparation {
        #[arg(help = ui_text::tr!("cli_args.store_separation_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.store_separation_release_help"))]
        #[arg(long, conflicts_with = "report")]
        release: bool,
        #[arg(help = ui_text::tr!("cli_args.store_separation_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.store_separation_start_time_help"))]
        #[arg(long, value_name = "S")]
        start_time: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.store_separation_end_time_help"))]
        #[arg(long, value_name = "S")]
        end_time: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.store_separation_coarsen_help"))]
        #[arg(long, value_name = "N")]
        coarsen: Option<u32>,
    },
    // ADV-21
    #[command(long_about = ui_text::tr!("cli_args.multi_rotor_long_about"))]
    MultiRotor {
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_rpm_help"))]
        #[arg(
            long,
            value_name = "A,B",
            value_delimiter = ',',
            allow_negative_numbers = true
        )]
        rpm: Option<Vec<f64>>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_radius_help"))]
        #[arg(long)]
        radius: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_blades_help"))]
        #[arg(long)]
        blades: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_pitch_help"))]
        #[arg(long, allow_negative_numbers = true)]
        pitch: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_inflow_help"))]
        #[arg(long)]
        inflow: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_revolutions_help"))]
        #[arg(long)]
        revolutions: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.multi_rotor_duct_iterations_help"))]
        #[arg(long)]
        duct_iterations: Option<u32>,
    },
    // ADV-24
    #[command(long_about = ui_text::tr!("cli_args.fan_curve_long_about"))]
    FanCurve {
        #[arg(help = ui_text::tr!("cli_args.fan_curve_cases_help"))]
        #[arg(required = true)]
        cases: Vec<std::path::PathBuf>,
        #[arg(help = ui_text::tr!("cli_args.fan_curve_inlet_help"))]
        #[arg(long, default_value = "inlet")]
        inlet: String,
        #[arg(help = ui_text::tr!("cli_args.fan_curve_outlet_help"))]
        #[arg(long, default_value = "outlet")]
        outlet: String,
        #[arg(help = ui_text::tr!("cli_args.fan_curve_density_help"))]
        #[arg(long, default_value_t = 1.2)]
        density: f64,
        #[arg(help = ui_text::tr!("cli_args.fan_curve_reference_help"))]
        #[arg(long)]
        reference: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.fan_curve_out_help"))]
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    // ADV-18
    #[command(long_about = ui_text::tr!("cli_args.rotor_performance_long_about"))]
    RotorPerformance {
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_patches_help"))]
        #[arg(long, value_name = "A,B", value_delimiter = ',', required = true)]
        patches: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_radius_help"))]
        #[arg(long)]
        radius: f64,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_rpm_help"))]
        #[arg(long)]
        rpm: f64,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_axis_help"))]
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        axis: Option<Vec<f64>>,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_origin_help"))]
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        origin: Option<Vec<f64>>,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_speed_help"))]
        #[arg(long, default_value_t = 0.0)]
        speed: f64,
        #[arg(help = ui_text::tr!("cli_args.rotor_performance_density_help"))]
        #[arg(long, default_value_t = 1.225)]
        density: f64,
    },
    // ADV-23
    #[command(long_about = ui_text::tr!("cli_args.rotor_sweep_long_about"))]
    RotorSweep {
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_base_help"))]
        base: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_out_help"))]
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_kind_help"))]
        #[arg(long, value_parser = ["tip-speed-ratio", "advance-ratio", "rotation-rate"])]
        kind: String,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_values_help"))]
        #[arg(long, value_delimiter = ',', required = true)]
        values: Vec<f64>,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_radius_help"))]
        #[arg(long)]
        radius: f64,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_fixed_help"))]
        #[arg(long, default_value_t = 0.0)]
        fixed: f64,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_patches_help"))]
        #[arg(long, value_delimiter = ',')]
        patches: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_axis_help"))]
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        axis: Option<Vec<f64>>,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_origin_help"))]
        #[arg(long, value_name = "X,Y,Z", value_delimiter = ',', num_args = 3)]
        origin: Option<Vec<f64>>,
        #[arg(help = ui_text::tr!("cli_args.rotor_sweep_density_help"))]
        #[arg(long, default_value_t = 1.225)]
        density: f64,
    },
    // ADV-14
    FlatPlate {
        #[arg(help = ui_text::tr!("cli_args.flat_plate_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.flat_plate_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.flat_plate_tu_help"))]
        #[arg(long, value_name = "PERCENT")]
        tu: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.flat_plate_speed_help"))]
        #[arg(long, value_name = "M_S")]
        speed: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.flat_plate_length_help"))]
        #[arg(long, value_name = "M")]
        length: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.flat_plate_cell_x_help"))]
        #[arg(long, value_name = "M")]
        cell_x: Option<f64>,
    },
    // ADV-19
    ActuatorDisk {
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_ct_help"))]
        #[arg(long)]
        ct: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_speed_help"))]
        #[arg(long, value_name = "M_S")]
        speed: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_radius_help"))]
        #[arg(long, value_name = "M")]
        radius: Option<f64>,
        // ADV-20
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_wind_tunnel_help"))]
        #[arg(long)]
        wind_tunnel: bool,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_refine_help"))]
        #[arg(long, value_name = "N")]
        refine: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_blade_element_help"))]
        #[arg(long)]
        blade_element: bool,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_cell_size_help"))]
        #[arg(long, value_name = "M")]
        cell_size: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.actuator_disk_pitch_help"))]
        #[arg(long, value_name = "DEG")]
        pitch: Option<f64>,
    },
    #[command(hide = true)]
    // ADV-19
    #[command(about = ui_text::tr!("cli_args.actuator_line_about"))]
    ActuatorLine {
        #[arg(help = ui_text::tr!("cli_args.actuator_line_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.actuator_line_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.actuator_line_lift_help"))]
        #[arg(long, value_name = "M4_S2")]
        lift: Option<f64>,
    },
    #[command(hide = true)]
    // ADV-10
    #[command(about = ui_text::tr!("cli_args.ramp_inlet_about"))]
    RampInlet {
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_mach_help"))]
        #[arg(long, value_name = "MACH")]
        mach: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_turn1_help"))]
        #[arg(long, value_name = "DEG")]
        turn1: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_turn2_help"))]
        #[arg(long, value_name = "DEG")]
        turn2: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.ramp_inlet_cell_help"))]
        #[arg(long, value_name = "M")]
        cell: Option<f64>,
    },
    #[command(hide = true)]
    // ADV-10
    #[command(about = ui_text::tr!("cli_args.inlet_analysis_about"))]
    InletAnalysis {
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_axis_help"))]
        #[arg(long, value_name = "AXIS", default_value = "x")]
        axis: String,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_position_help"))]
        #[arg(long, value_name = "M", allow_hyphen_values = true)]
        position: f64,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_cut_axis_help"))]
        #[arg(long, value_name = "AXIS", default_value = "y")]
        cut_axis: String,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_range_help"))]
        #[arg(long, value_name = "LO,HI", allow_hyphen_values = true)]
        range: String,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_pressure_help"))]
        #[arg(long, value_name = "PA")]
        pressure: f64,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_temperature_help"))]
        #[arg(long, value_name = "K")]
        temperature: f64,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_mach_help"))]
        #[arg(long, value_name = "MACH")]
        mach: f64,
        #[arg(help = ui_text::tr!("cli_args.inlet_analysis_capture_area_help"))]
        #[arg(long, value_name = "M2")]
        capture_area: Option<f64>,
    },
    // ADV-25
    FallingSphere {
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_diameter_help"))]
        #[arg(long, value_name = "M")]
        diameter: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_density_help"))]
        #[arg(long, value_name = "KG_M3")]
        density: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_prescribed_speed_help"))]
        #[arg(long, value_name = "M_S")]
        prescribed_speed: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.falling_sphere_spin_help"))]
        #[arg(long)]
        spin: bool,
    },
    // ADV-18
    HoverRotor {
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_collective_help"))]
        #[arg(long, value_name = "DEG")]
        collective: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_rpm_help"))]
        #[arg(long, value_name = "RPM")]
        rpm: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_level_help"))]
        #[arg(long, value_name = "N")]
        level: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_layers_help"))]
        #[arg(long, value_name = "N")]
        layers: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_edge_levels_help"))]
        #[arg(long, value_name = "N")]
        edge_levels: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_iterations_help"))]
        #[arg(long, value_name = "N")]
        iterations: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_first_order_help"))]
        #[arg(long)]
        first_order: bool,
        #[arg(help = ui_text::tr!("cli_args.hover_rotor_althoff_help"))]
        #[arg(long)]
        althoff: bool,
    },
    // ADV-11
    NozzleCase {
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_report_help"))]
        #[arg(long)]
        report: bool,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_pressure_ratio_help"))]
        #[arg(long)]
        pressure_ratio: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_ambient_pressure_help"))]
        #[arg(long, value_name = "PA")]
        ambient_pressure: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_area_ratio_help"))]
        #[arg(long)]
        area_ratio: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_plume_length_help"))]
        #[arg(long, value_name = "HEIGHTS")]
        plume_length: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.nozzle_case_plume_height_help"))]
        #[arg(long, value_name = "HEIGHTS")]
        plume_height: Option<f64>,
    },
    // ADV-09
    PulseCase {
        #[arg(help = ui_text::tr!("cli_args.pulse_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.pulse_case_outlet_help"))]
        #[arg(long, default_value = "non-reflecting")]
        outlet: String,
        #[arg(help = ui_text::tr!("cli_args.pulse_case_relaxation_length_help"))]
        #[arg(long, value_name = "M", default_value_t = 1.0)]
        relaxation_length: f64,
        #[arg(help = ui_text::tr!("cli_args.pulse_case_report_help"))]
        #[arg(long)]
        report: bool,
    },
    // ADV-30
    PorousCase {
        #[arg(help = ui_text::tr!("cli_args.porous_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.porous_case_darcy_help"))]
        #[arg(long, value_name = "PER_M2", default_value_t = 1.0e6)]
        darcy: f64,
        #[arg(help = ui_text::tr!("cli_args.porous_case_forchheimer_help"))]
        #[arg(long, value_name = "PER_M", default_value_t = 100.0)]
        forchheimer: f64,
        #[arg(help = ui_text::tr!("cli_args.porous_case_zone_length_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.2)]
        zone_length: f64,
        #[arg(help = ui_text::tr!("cli_args.porous_case_screen_k_help"))]
        #[arg(long, value_name = "K")]
        screen_k: Option<f64>,
        #[arg(help = ui_text::tr!("cli_args.porous_case_velocity_help"))]
        #[arg(long, value_name = "M_S", default_value_t = 1.0)]
        velocity: f64,
        #[arg(help = ui_text::tr!("cli_args.porous_case_report_help"))]
        #[arg(long)]
        report: bool,
    },
    // ADV-17
    AblCase {
        #[arg(help = ui_text::tr!("cli_args.abl_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.abl_case_u_ref_help"))]
        #[arg(long, value_name = "M_S", default_value_t = 10.0)]
        u_ref: f64,
        #[arg(help = ui_text::tr!("cli_args.abl_case_z_ref_help"))]
        #[arg(long, value_name = "M", default_value_t = 20.0)]
        z_ref: f64,
        #[arg(help = ui_text::tr!("cli_args.abl_case_z0_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.1)]
        z0: f64,
        #[arg(help = ui_text::tr!("cli_args.abl_case_displacement_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.0)]
        displacement: f64,
    },
    // ADV-29
    HeatedPlate {
        #[arg(help = ui_text::tr!("cli_args.heated_plate_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.heated_plate_heat_flux_help"))]
        #[arg(long, value_name = "W_M2", default_value_t = 1000.0)]
        heat_flux: f64,
        #[arg(help = ui_text::tr!("cli_args.heated_plate_solid_thickness_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.01)]
        solid_thickness: f64,
        #[arg(help = ui_text::tr!("cli_args.heated_plate_solid_conductivity_help"))]
        #[arg(long, value_name = "W_MK", default_value_t = 1.0)]
        solid_conductivity: f64,
        #[arg(help = ui_text::tr!("cli_args.heated_plate_fluid_thickness_help"))]
        #[arg(long, value_name = "M", default_value_t = 0.002)]
        fluid_thickness: f64,
        #[arg(help = ui_text::tr!("cli_args.heated_plate_report_help"))]
        #[arg(long)]
        report: bool,
    },
    // ADV-35
    ScalarBalance {
        #[arg(help = ui_text::tr!("cli_args.scalar_balance_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.scalar_balance_name_help"))]
        #[arg(long, default_value = "tracer")]
        name: String,
    },
    // ADV-37
    BendCase {
        #[arg(help = ui_text::tr!("cli_args.bend_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.bend_case_diameter_help"))]
        #[arg(long, value_name = "M")]
        diameter: f64,
        #[arg(help = ui_text::tr!("cli_args.bend_case_bend_radius_help"))]
        #[arg(long, value_name = "M")]
        bend_radius: f64,
        #[arg(help = ui_text::tr!("cli_args.bend_case_inlet_length_help"))]
        #[arg(long, value_name = "M")]
        inlet_length: f64,
        #[arg(help = ui_text::tr!("cli_args.bend_case_outlet_length_help"))]
        #[arg(long, value_name = "M")]
        outlet_length: f64,
        #[arg(help = ui_text::tr!("cli_args.bend_case_flow_rate_help"))]
        #[arg(long, value_name = "M3_S")]
        flow_rate: f64,
        #[arg(help = ui_text::tr!("cli_args.bend_case_fluid_help"))]
        #[arg(long, value_name = "NAME")]
        fluid: Option<String>,
    },
    // ADV-37, NUM-03
    FlowBalance {
        #[arg(help = ui_text::tr!("cli_args.flow_balance_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.flow_balance_density_help"))]
        #[arg(long, value_name = "KG_M3", default_value_t = 1.0)]
        density: f64,
        #[arg(help = ui_text::tr!("cli_args.flow_balance_compressible_help"))]
        #[arg(long)]
        compressible: bool,
        #[arg(help = ui_text::tr!("cli_args.flow_balance_from_help"))]
        #[arg(long, requires = "to")]
        from: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.flow_balance_to_help"))]
        #[arg(long, requires = "from")]
        to: Option<String>,
        // NUM-16
        #[arg(help = ui_text::tr!("cli_args.flow_balance_force_direction_help"))]
        #[arg(long, value_name = "DIR")]
        force_direction: Option<String>,
        // NUM-16
        #[arg(help = ui_text::tr!("cli_args.flow_balance_force_method_help"))]
        #[arg(long, value_name = "METHOD", default_value = "surface")]
        force_method: String,
    },
    // MIL-08
    StudyDerivatives {
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_study_help"))]
        study: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_sweep_help"))]
        #[arg(long, value_name = "PARAMETER", default_value = "alpha")]
        sweep: String,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_alpha_param_help"))]
        #[arg(long, value_name = "PARAMETER", default_value = "alpha")]
        alpha_param: String,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_beta_param_help"))]
        #[arg(long, value_name = "PARAMETER", default_value = "beta")]
        beta_param: String,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_alpha0_help"))]
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.0,
            allow_negative_numbers = true
        )]
        alpha0: f64,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_beta0_help"))]
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.0,
            allow_negative_numbers = true
        )]
        beta0: f64,
        #[arg(help = ui_text::tr!("cli_args.study_derivatives_axes_help"))]
        #[arg(long, value_name = "A,B", value_delimiter = ',', default_value = "stability,body", value_parser = ["body", "stability", "wind"])]
        axes: Vec<String>,
    },
    // NUM-11
    #[command(long_about = ui_text::tr!("cli_args.lhs_design_long_about"))]
    LhsDesign {
        #[arg(help = ui_text::tr!("cli_args.lhs_design_vars_help"))]
        #[arg(long = "var", value_name = "SPEC", required = true)]
        vars: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.lhs_design_samples_help"))]
        #[arg(long, value_name = "N", default_value_t = 100)]
        samples: usize,
        #[arg(help = ui_text::tr!("cli_args.lhs_design_seed_help"))]
        #[arg(long, value_name = "N", default_value_t = 1)]
        seed: u64,
        #[arg(help = ui_text::tr!("cli_args.lhs_design_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    // NUM-11
    PropagateUncertainty {
        #[arg(help = ui_text::tr!("cli_args.propagate_uncertainty_study_help"))]
        study: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.propagate_uncertainty_coefficient_help"))]
        #[arg(long, value_name = "NAME")]
        coefficient: String,
    },
    // INT-12
    #[command(long_about = ui_text::tr!("cli_args.optimize_long_about"))]
    Optimize {
        #[arg(help = ui_text::tr!("cli_args.optimize_vars_help"))]
        #[arg(long = "var", value_name = "SPEC", required = true)]
        vars: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.optimize_evaluator_help"))]
        #[arg(long, value_name = "PROGRAM")]
        evaluator: String,
        #[arg(help = ui_text::tr!("cli_args.optimize_evaluator_args_help"))]
        #[arg(long = "evaluator-arg", value_name = "ARG", allow_hyphen_values = true)]
        evaluator_args: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.optimize_evals_help"))]
        #[arg(long, value_name = "N", default_value_t = 20)]
        evals: usize,
        #[arg(help = ui_text::tr!("cli_args.optimize_tolerance_help"))]
        #[arg(long, value_name = "TOL", default_value_t = 0.0)]
        tolerance: f64,
        #[arg(help = ui_text::tr!("cli_args.optimize_tool_help"))]
        #[arg(long, value_name = "PROGRAM")]
        tool: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.optimize_tool_args_help"))]
        #[arg(long = "tool-arg", value_name = "ARG", allow_hyphen_values = true)]
        tool_args: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.optimize_out_help"))]
        #[arg(long, value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    // INT-14
    Surrogate {
        #[arg(help = ui_text::tr!("cli_args.surrogate_study_help"))]
        study: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.surrogate_coefficient_help"))]
        #[arg(long, value_name = "NAME")]
        coefficient: String,
        #[arg(help = ui_text::tr!("cli_args.surrogate_params_help"))]
        #[arg(long, value_name = "A,B", value_delimiter = ',')]
        params: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.surrogate_at_help"))]
        #[arg(long, value_name = "POINT", allow_hyphen_values = true)]
        at: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.surrogate_table_help"))]
        #[arg(long, value_name = "FILE")]
        table: Option<std::path::PathBuf>,
    },
    // PRJ-02
    NewCase {
        #[arg(help = ui_text::tr!("cli_args.new_case_case_help"))]
        #[arg(required_unless_present = "list")]
        case: Option<std::path::PathBuf>,
        #[arg(help = ui_text::tr!("cli_args.new_case_template_help"))]
        #[arg(long, value_name = "NAME", required_unless_present = "list")]
        template: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.new_case_list_help"))]
        #[arg(long)]
        list: bool,
        #[arg(help = ui_text::tr!("cli_args.new_case_plugins_help"))]
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    // INT-05
    Plugins {
        #[arg(help = ui_text::tr!("cli_args.plugins_plugins_help"))]
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    // INT-05
    ApplyMeshRecipe {
        #[arg(help = ui_text::tr!("cli_args.apply_mesh_recipe_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.apply_mesh_recipe_recipe_help"))]
        recipe: String,
        #[arg(help = ui_text::tr!("cli_args.apply_mesh_recipe_replace_help"))]
        #[arg(long)]
        replace: bool,
        #[arg(help = ui_text::tr!("cli_args.apply_mesh_recipe_plugins_help"))]
        #[arg(long, value_name = "DIR")]
        plugins: Option<std::path::PathBuf>,
    },
    // PRJ-10
    Note {
        #[arg(help = ui_text::tr!("cli_args.note_dir_help"))]
        dir: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.note_name_help"))]
        name: String,
        #[arg(help = ui_text::tr!("cli_args.note_on_help"))]
        #[arg(long, value_name = "WHAT", default_value = "project")]
        on: String,
        #[arg(help = ui_text::tr!("cli_args.note_text_help"))]
        #[arg(long, value_name = "TEXT")]
        text: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.note_add_tags_help"))]
        #[arg(long = "add-tag", value_name = "TAG")]
        add_tags: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.note_remove_tags_help"))]
        #[arg(long = "remove-tag", value_name = "TAG")]
        remove_tags: Vec<String>,
    },
    // PRJ-11, PRJ-10
    Search {
        #[arg(help = ui_text::tr!("cli_args.search_dir_help"))]
        dir: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.search_text_help"))]
        #[arg(long, value_name = "WORDS", default_value = "")]
        text: String,
        #[arg(help = ui_text::tr!("cli_args.search_tags_help"))]
        #[arg(long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.search_solver_help"))]
        #[arg(long, value_name = "SOLVER")]
        solver: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.search_since_help"))]
        #[arg(long, value_name = "DATE")]
        since: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.search_until_help"))]
        #[arg(long, value_name = "DATE")]
        until: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.search_kind_help"))]
        #[arg(long, value_name = "KIND", value_parser = ["project", "case", "run"])]
        kind: Option<String>,
    },
    // INT-18
    CompressCase {
        #[arg(help = ui_text::tr!("cli_args.compress_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.compress_case_apply_help"))]
        #[arg(long)]
        apply: bool,
        #[arg(help = ui_text::tr!("cli_args.compress_case_restore_help"))]
        #[arg(long)]
        restore: bool,
    },
    // INT-17
    InSituCase {
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_slices_help"))]
        #[arg(long = "slice", value_name = "NAME=P:N")]
        slices: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_fields_help"))]
        #[arg(long = "field", value_name = "FIELD", value_delimiter = ',')]
        fields: Vec<String>,
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_every_help"))]
        #[arg(long, value_name = "STEPS", default_value_t = 50)]
        every: u32,
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_full_every_help"))]
        #[arg(long, value_name = "STEPS")]
        full_every: Option<u32>,
        #[arg(help = ui_text::tr!("cli_args.in_situ_case_off_help"))]
        #[arg(long)]
        off: bool,
    },
    // INT-15
    ClusterJob {
        #[arg(help = ui_text::tr!("cli_args.cluster_job_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_scheduler_help"))]
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_ranks_help"))]
        #[arg(long, value_name = "N", default_value_t = 1)]
        ranks: u32,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_nodes_help"))]
        #[arg(long, value_name = "N", default_value_t = 1)]
        nodes: u32,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_wall_time_help"))]
        #[arg(long, value_name = "HH:MM:SS", default_value = "01:00:00")]
        wall_time: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_queue_help"))]
        #[arg(long, value_name = "NAME")]
        queue: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_account_help"))]
        #[arg(long, value_name = "NAME")]
        account: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_solver_help"))]
        #[arg(long, value_name = "APP", default_value = "simpleFoam")]
        solver: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_bashrc_help"))]
        #[arg(
            long,
            value_name = "PATH",
            default_value = "/opt/openfoam2406/etc/bashrc"
        )]
        bashrc: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_job_name_help"))]
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    // RUN-14
    ClusterRun {
        #[arg(help = ui_text::tr!("cli_args.cluster_run_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_to_help"))]
        #[arg(long, value_name = "HOST:FOLDER")]
        to: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_scheduler_help"))]
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_ranks_help"))]
        #[arg(long, value_name = "N", default_value_t = 1)]
        ranks: u32,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_nodes_help"))]
        #[arg(long, value_name = "N", default_value_t = 1)]
        nodes: u32,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_wall_time_help"))]
        #[arg(long, value_name = "HH:MM:SS", default_value = "01:00:00")]
        wall_time: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_queue_help"))]
        #[arg(long, value_name = "NAME")]
        queue: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_account_help"))]
        #[arg(long, value_name = "NAME")]
        account: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_solver_help"))]
        #[arg(long, value_name = "APP")]
        solver: Option<String>,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_bashrc_help"))]
        #[arg(
            long,
            value_name = "PATH",
            default_value = "/opt/openfoam2406/etc/bashrc"
        )]
        bashrc: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_run_poll_seconds_help"))]
        #[arg(long, value_name = "SECONDS", default_value_t = 2)]
        poll_seconds: u64,
    },
    // INT-15
    ClusterPush {
        #[arg(help = ui_text::tr!("cli_args.cluster_push_case_help"))]
        case: std::path::PathBuf,
        #[arg(help = ui_text::tr!("cli_args.cluster_push_to_help"))]
        #[arg(long, value_name = "HOST:FOLDER")]
        to: String,
    },
    // INT-15
    ClusterPull {
        #[arg(help = ui_text::tr!("cli_args.cluster_pull_from_help"))]
        from: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_pull_into_help"))]
        #[arg(long, value_name = "FOLDER")]
        into: std::path::PathBuf,
    },
    // INT-15
    ClusterSubmit {
        #[arg(help = ui_text::tr!("cli_args.cluster_submit_case_help"))]
        case: String,
        #[arg(help = ui_text::tr!("cli_args.cluster_submit_scheduler_help"))]
        #[arg(long, value_name = "SCHEDULER", value_parser = ["slurm", "pbs"])]
        scheduler: String,
    },
    // INT-24
    AccessLog {
        #[arg(help = ui_text::tr!("cli_args.access_log_lines_help"))]
        #[arg(long, value_name = "N", default_value_t = 50)]
        lines: usize,
    },
    #[command(about = ui_text::tr!("cli_args.self_check_logging_about"))]
    #[command(hide = true)]
    SelfCheckLogging,
}
impl Command {
    /// The headless options a `run-script` invocation gave (`None` for other commands).
    pub fn headless_options(&self) -> Option<HeadlessOptions> {
        match self {
            Command::RunScript { openfoam, .. } => {
                #[allow(unused_mut)]
                let mut options = HeadlessOptions {
                    openfoam: openfoam.clone(),
                    ..HeadlessOptions::default()
                };
                #[cfg(debug_assertions)]
                if let Command::RunScript {
                    stub_backend,
                    stub_installations,
                    stub_outcomes,
                    app_state,
                    ..
                } = self
                {
                    options.stub_backend = *stub_backend;
                    options.stub_outcomes = stub_outcomes.clone();
                    options.stub_installations = stub_installations.clone();
                    options.app_state = app_state.clone();
                }
                Some(options)
            }
            _ => None,
        }
    }
}

/// How a headless run finds its OpenFOAM installation and backend.
#[derive(Clone, Debug, Default)]
pub struct HeadlessOptions {
    /// `--openfoam <distribution>:<version>`.
    pub openfoam: Option<String>,
    /// Debug builds only: the deterministic stub sweep.
    pub stub_backend: bool,
    /// Debug builds only: each stub case's fixed outcome (see `--stub-outcomes`).
    pub stub_outcomes: Option<String>,
    /// Debug builds only: the fixture probe's installations (see `fixture_probe`).
    pub stub_installations: Option<String>,
    /// Debug builds only: the app state file holding the saved choice.
    pub app_state: Option<std::path::PathBuf>,
}

/// The installation `Settings > OpenFOAM` saved, from the GUI's own state file (TOR-04-WjjeUwT).
/// Every other field of that file is ignored here.
#[derive(serde::Deserialize, Default)]
struct SavedState {
    #[serde(default)]
    openfoam: crate::screens::openfoam_settings::OpenFoamChoice,
}

/// The fixture probe the CLI tests describe with `--stub-installations`: `none` (no WSL2
/// distribution), or `;`-separated `<distribution>` / `<distribution>|<version>|<folder>`
/// entries.
pub fn fixture_probe(spec: &str) -> stub_backend::FixtureProbe {
    let probe = stub_backend::FixtureProbe::new();
    if spec.trim() == "wsl-missing" {
        probe.set_wsl_missing(true);
        return probe;
    }
    for entry in spec
        .split(';')
        .map(str::trim)
        .filter(|e| !e.is_empty() && *e != "none")
    {
        let mut parts = entry.split('|');
        let distribution = parts.next().unwrap_or_default();
        match (parts.next(), parts.next()) {
            (Some(version), Some(folder)) => probe.install(distribution, folder, version),
            _ => probe.add_distribution(distribution),
        }
    }
    probe
}

/// Why a headless run has no installation to use: the exit code and the stderr text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoInstallation {
    pub exit_code: i32,
    pub message: String,
}

/// TOR-04-b7idm8a / TOR-04-MVwrYN1 / TOR-04-bUeOlDv / TOR-04-xubz6h0 / TOR-04-LbVVre3 /
/// TOR-04-8860YfY / TOR-04-uNb7Htu: the installation a headless run uses — the `--openfoam`
/// option, else the one chosen in Settings > OpenFOAM, else the single one detected — checked
/// against what is really installed. Nothing has started when this refuses.
pub fn resolve_installation(
    option: Option<&str>,
    saved: &crate::screens::openfoam_settings::OpenFoamChoice,
    probe: &dyn wsl2_bridge::installation::InstallationProbe,
) -> Result<wsl2_bridge::OpenFoamInstallation, NoInstallation> {
    let mut extra = saved.added.clone();
    extra.extend(saved.chosen.iter().cloned());
    let refuse = |exit_code, message: String| NoInstallation { exit_code, message };
    // Review fix: a missing or unreachable WSL is named as itself, never as "no installation".
    let found = match crate::screens::openfoam_settings::scan(probe, &extra) {
        Ok(listing) => listing.installations(),
        Err(wsl2_bridge::installation::ProbeError::WslMissing) => {
            return Err(refuse(
                EXIT_OPERATIONAL_FAILURE,
                ui_text::tr!("cli.error_wsl_is_not_installed_on").to_string(),
            ))
        }
        Err(e) => {
            return Err(refuse(
                EXIT_OPERATIONAL_FAILURE,
                ui_text::tr!("cli.error_the_wsl2_distributions_could_not", e = e),
            ))
        }
    };
    if let Some(option) = option {
        if let Some(found) = option.split_once(':').and_then(|(distribution, version)| {
            found
                .iter()
                .find(|i| i.distribution == distribution && i.version.label() == version)
        }) {
            return Ok(found.clone());
        }
        if found.is_empty() {
            return Err(refuse(EXIT_OPERATIONAL_FAILURE, none_found_message()));
        }
        let keys: Vec<String> = found.iter().map(|i| i.key()).collect();
        return Err(refuse(
            EXIT_INVALID_INVOCATION,
            ui_text::tr!(
                "cli.error_openfoam_installation_was_not_found",
                option = option,
                keys = keys.join(", ")
            ),
        ));
    }
    if let Some(chosen) = &saved.chosen {
        return found
            .iter()
            .find(|i| i.same_place(chosen) && i.version == chosen.version)
            .cloned()
            .ok_or_else(|| {
                refuse(
                    EXIT_OPERATIONAL_FAILURE,
                    ui_text::tr!(
                        "cli.error_the_chosen_openfoam_installation_at",
                        key = chosen.key(),
                        path = chosen.path
                    ),
                )
            });
    }
    match found.as_slice() {
        [] => Err(refuse(EXIT_OPERATIONAL_FAILURE, none_found_message())),
        [only] => Ok(only.clone()),
        _ => Err(refuse(
            EXIT_OPERATIONAL_FAILURE,
            ui_text::tr!("cli.error_no_openfoam_installation_is_chosen").to_string(),
        )),
    }
}

/// TOR-04-8860YfY.
fn none_found_message() -> String {
    ui_text::tr!("cli.error_no_openfoam_installation_was_found").to_string()
}

/// Exit codes per TOR-01-WdZJz4m: 0 success, 1 operational failure, 2 invalid invocation.
pub const EXIT_SUCCESS: i32 = 0;
pub const EXIT_OPERATIONAL_FAILURE: i32 = 1;
pub const EXIT_INVALID_INVOCATION: i32 = 2;

/// PRJ-07: `orion export-case <CASE> <DEST>`. Returns the exit code.
pub fn export_case(case: &std::path::Path, dest: &std::path::Path) -> i32 {
    // MIL-07: a project's case carries the project's handling marking into the export. A marking
    // that cannot be read stops the export, so marked data never leaves unmarked.
    let marking = match project_store::marking::HandlingMarking::for_case_dir(case) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{}", marking_unreadable(&e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let wsl = wsl2_bridge::windows_to_wsl_path(case).ok();
    match crate::case_export::export_case(case, dest, wsl.as_deref(), &marking) {
        Ok(report) => {
            let name = dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!("export-case: exported {} files", report.files_copied);
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("export-case: {e}");
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-03: `orion branch-case <CASE> --out <DIR> --set name=value`. Returns the exit code.
pub fn branch_case(case: &std::path::Path, out: &std::path::Path, set: &str) -> i32 {
    if let Err(e) = crate::branch_case::parse_change(set) {
        eprintln!("{}", ui_text::tr!("cli.error", e = e));
        return EXIT_INVALID_INVOCATION;
    }
    match crate::branch_case::branch_case(case, out, set) {
        Ok(report) => {
            let name = out
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!(
                "branch-case: {} linked, {} copied",
                report.copy.linked_files,
                report.copy.copied_files
            );
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("branch-case: {e}");
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MIL-06: `orion import-evidence <PACKAGE> <DEST>`. Returns the exit code.
pub fn import_evidence(package: &std::path::Path, dest: &std::path::Path) -> i32 {
    match crate::evidence_package::import_package(package, dest) {
        Ok(report) => {
            let name = dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: the folder name only
                .unwrap_or_default();
            tracing::info!("import-evidence: {} files verified", report.files_verified);
            println!("{}", report.summary(&name));
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("import-evidence: {e}");
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// VER-17: `orion rollback` — see `Command::Rollback`.
pub fn rollback(install_dir: Option<&std::path::Path>) -> i32 {
    let program = std::env::current_exe().ok();
    let folder = install_dir.map(std::path::Path::to_path_buf).or_else(|| {
        program
            .as_deref()?
            .parent()
            .map(std::path::Path::to_path_buf)
    });
    let Some(folder) = folder else {
        eprintln!("{}", ui_text::tr!("cli.error_orion_could_not_find_its"));
        return 1;
    };
    if release_update::previous_version(&folder).is_none() {
        eprintln!(
            "{}",
            ui_text::tr!(
                "cli.error_2",
                release_update = release_update::UpdateError::NothingToRollBack
            )
        );
        return 1;
    }
    // The program being replaced may be this one.
    let running = program.filter(|p| p.parent() == Some(folder.as_path()));
    if let Some(program) = running {
        if let Err(e) = release_update::free_running_program(&program) {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_orion_s_program_file_could", e = e)
            );
            return 1;
        }
    }
    match release_update::roll_back(&folder) {
        Ok(version) => {
            // not-ui-text: machine-read stdout line
            println!("restored v{version}");
            0
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            1
        }
    }
}

/// MIL-14: `orion version-description` — see `Command::VersionDescription`.
pub fn version_description(files: &[std::path::PathBuf], out: &std::path::Path) -> i32 {
    match crate::version_description::write(files, out, &change_history::now_rfc3339()) {
        Ok(line) => {
            println!("{line}");
            EXIT_SUCCESS
        }
        Err(e) => {
            tracing::error!("version-description: {e}");
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_check_the_file_names_then", e = e)
            );
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MIL-07: the error when a project's marking file cannot be read.
/// MIL-03 / MIL-07: the identity and the project's marking for a file `orion` writes from
/// `case`. The WSL2 distribution is the one chosen in Settings > OpenFOAM, when saved. A marking
/// that cannot be read stops the export (`Err` holds the message), so marked data never leaves
/// unmarked.
pub fn cli_export_stamp(
    case: &std::path::Path,
) -> Result<crate::export_stamp::ExportStamp, String> {
    let marking = project_store::marking::HandlingMarking::for_case_dir(case)
        .map_err(|e| marking_unreadable(&e))?;
    let saved: Option<SavedState> =
        crate::state_file::StateFile::in_app_data().and_then(|f| f.load());
    let chosen = saved.and_then(|s| s.openfoam.chosen);
    Ok(crate::export_stamp::ExportStamp::new(
        Some(crate::config_identity(case, chosen.as_ref())),
        marking,
    ))
}

fn marking_unreadable(e: &std::io::Error) -> String {
    ui_text::tr!("cli.error_the_project_s_handling_marking", e = e)
}

/// The case folders `paths` name: each path that is a case (has system/controlDict) itself, and
/// for any other folder, its sub-folders that are cases, in name order.
pub fn polar_case_dirs(paths: &[std::path::PathBuf]) -> Vec<std::path::PathBuf> {
    let is_case = |p: &std::path::Path| p.join("system").join("controlDict").is_file();
    let mut out = Vec::new();
    for path in paths {
        if is_case(path) {
            out.push(path.clone());
            continue;
        }
        let mut subs: Vec<_> = std::fs::read_dir(path)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| is_case(p))
                    .collect()
            })
            .unwrap_or_default();
        subs.sort();
        if subs.is_empty() {
            // Keep it so reading it reports what is missing.
            out.push(path.clone());
        }
        out.extend(subs);
    }
    out
}

/// INT-13: `orion merge-studies` — see `Command::MergeStudies`.
pub fn merge_studies(
    first: &std::path::Path,
    second: &std::path::Path,
    out: &std::path::Path,
) -> i32 {
    let merged = match crate::study_merge::merge_files(first, second) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let csv = crate::study_merge::table_csv(&merged.table);
    if let Err(e) = project_store::atomic_write::atomic_write(out, csv.as_bytes()) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_choose_a", name = name, e = e)
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{}", crate::study_merge::outcome_text(&merged, &name));
    EXIT_SUCCESS
}

/// ADV-32 / FAA-11: `orion droplet-case` — see `Command::DropletCase`.
pub fn droplet_case(case: &std::path::Path, conditions: &std::path::Path) -> i32 {
    let name = conditions
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = match std::fs::read_to_string(conditions) {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_could_not_read_check_the",
                    name = name,
                    kind = e.kind()
                )
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let droplets: case_writer::icing::DropletCase = match serde_json::from_str(&text) {
        Ok(d) => d,
        Err(e) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_is_not_a_droplet_case", name = name, e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    match case_writer::icing::write_cloud_files(case, &droplets) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.droplet_case_wrote_the_droplet_files",
                    positions = droplets.window.positions().len(),
                    released_mass_kg = format!("{:.3e}", droplets.released_mass_kg())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-35: `orion scalar-balance` — see `Command::ScalarBalance`.
pub fn scalar_balance(case: &std::path::Path, name: &str) -> i32 {
    match case_writer::passive_scalar::tracer_balance(case, name) {
        Ok(b) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.scalar_balance_in_out_balance_error",
                    name = name,
                    inflow = format!("{:.6e}", b.inflow),
                    outflow = format!("{:.6e}", b.outflow),
                    error_percent = format!("{:.5}", b.error_percent)
                )
            );
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// FAA-11: `orion ice-shape` — see `Command::IceShape`.
pub fn ice_shape(
    case: &std::path::Path,
    patch: &str,
    ice_density: f64,
    out: &std::path::Path,
) -> i32 {
    match case_writer::ice_shape::accrete(case, patch, ice_density)
        .and_then(|shape| shape.write_files(out).map(|()| shape))
    {
        Ok(shape) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.ice_shape_parcels_stuck_on_kg",
                    hits = shape.hits(),
                    patch = patch,
                    water_mass_kg = format!("{:.4e}", shape.water_mass_kg()),
                    max_thickness_m = format!("{:.4e}", shape.max_thickness_m())
                )
            );
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-37: `orion bend-case` — see `Command::BendCase`.
pub fn bend_case(
    case: &std::path::Path,
    diameter: f64,
    bend_radius: f64,
    inlet_length: f64,
    outlet_length: f64,
    flow_rate: f64,
    fluid: Option<&str>,
) -> i32 {
    use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
    let fluid = match fluid {
        Some("water") | None => Fluid::water_20c(),
        Some("air") => Fluid::air_isa(),
        Some(other) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_the_fluid_is_not_in", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = case_writer::pipe_bend::BendSpec {
        pipe: PipeSpec {
            diameter_m: diameter,
            length_m: inlet_length + outlet_length,
            roughness_m: 0.0,
            developed_inlet: false,
            fluid,
            drive: PipeDrive::FlowRate(flow_rate),
        },
        bend_radius_m: bend_radius,
        inlet_length_m: inlet_length,
        outlet_length_m: outlet_length,
    };
    match case_writer::pipe_bend::write_bend_case(case, &spec) {
        Ok(s) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.bend_case_re_mean_velocity_m",
                    reynolds = format!("{:.0}", s.reynolds),
                    mean_velocity_m_s = format!("{:.4}", s.mean_velocity_m_s),
                    friction_factor = format!("{:.5}", s.friction_factor)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-16: `x`, `y`, `z` or three comma-separated numbers (not all zero) as a direction.
pub fn parse_force_direction(text: &str) -> Result<[f64; 3], String> {
    let bad = || ui_text::tr!("cli.the_force_direction_is_not_x", text = text);
    let v = match text.trim().to_ascii_lowercase().as_str() {
        "x" => [1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        "z" => [0.0, 0.0, 1.0],
        other => {
            let parts: Vec<f64> = other
                .split(',')
                .map(|t| t.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .map_err(|_| bad())?;
            let [a, b, c] = parts[..] else {
                return Err(bad());
            };
            [a, b, c]
        }
    };
    if v.iter().all(|c| c.is_finite()) && v.iter().any(|c| *c != 0.0) {
        Ok(v)
    } else {
        Err(bad())
    }
}

/// ADV-37: `orion flow-balance` — see `Command::FlowBalance`.
pub fn flow_balance(
    case: &std::path::Path,
    density: f64,
    compressible: bool,
    from: Option<&str>,
    to: Option<&str>,
    force: Option<(&str, &str)>,
) -> i32 {
    use post_processing::flow_balance::{flow_balance, pressure_loss};
    // NUM-16: the force options are checked before any file is read.
    let force = match force.map(|(direction, method)| {
        let direction = parse_force_direction(direction)?;
        let method =
            post_processing::domain_balance::ForceMethod::parse(method).ok_or_else(|| {
                ui_text::tr!("cli.unknown_force_method_use_force_method", method = method)
            })?;
        Ok::<_, String>((direction, method))
    }) {
        None => None,
        Some(Ok(f)) => Some(f),
        Some(Err(why)) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_INVALID_INVOCATION;
        }
    };
    if !density.is_finite() || density <= 0.0 {
        eprintln!("{}", ui_text::tr!("cli.error_density_must_be_above_0"));
        return EXIT_INVALID_INVOCATION;
    }
    let balance = match flow_balance(case, density) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    print!("{}", balance.report());
    // NUM-03: the momentum balance, and the energy balance of a compressible case.
    match post_processing::domain_balance::domain_balance(case, density, compressible) {
        Ok(domain) => {
            print!("{}", domain.report());
            if let Some((direction, method)) = force {
                match domain.momentum.force_comparison(direction) {
                    Ok(c) => print!("{}", c.report(method)),
                    Err(e) => {
                        eprintln!("{}", ui_text::tr!("cli.error", e = e));
                        return EXIT_INVALID_INVOCATION;
                    }
                }
            }
        }
        Err(e) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_the_momentum_balance_could_not", e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if let (Some(from), Some(to)) = (from, to) {
        match pressure_loss(case, &balance, from, to, density, true) {
            Ok(l) => println!(
                "{}",
                ui_text::tr!(
                    "cli.pressure_drop_to_static_pa_total",
                    from = l.from,
                    to = l.to,
                    static_drop_pa = format!("{:.6e}", l.static_drop_pa),
                    total_drop_pa = format!("{:.6e}", l.total_drop_pa),
                    reference_velocity_m_s = format!("{:.6e}", l.reference_velocity_m_s),
                    loss_coefficient = format!("{:.6}", l.loss_coefficient)
                )
            ),
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    EXIT_SUCCESS
}

/// PRJ-02: `orion new-case` — see `Command::NewCase`.
pub fn new_case(
    case: Option<&std::path::Path>,
    template: Option<&str>,
    list: bool,
    plugins: Option<&std::path::Path>,
) -> i32 {
    use crate::case_templates::CaseTemplate;
    if list {
        for t in CaseTemplate::ALL {
            println!("{}\t{}", t.slug(), t.label());
        }
        let loaded = load_plugins(plugins);
        for t in loaded.templates() {
            // not-ui-text: machine-read stdout line
            println!("plugin:{}\t{}", t.name(), t.title);
        }
        return EXIT_SUCCESS;
    }
    let (Some(case), Some(name)) = (case, template) else {
        eprintln!("{}", ui_text::tr!("cli.error_give_a_case_folder_and"));
        return EXIT_INVALID_INVOCATION;
    };
    if let Some(plugin_name) = name.strip_prefix("plugin:") {
        return new_plugin_case(case, plugin_name, plugins);
    }
    let Some(template) = CaseTemplate::from_slug(name) else {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_is_not_a_template_run", name = name)
        );
        return EXIT_INVALID_INVOCATION;
    };
    match crate::case_templates::write_template(case, template) {
        Ok(w) => {
            // not-ui-text: machine-read stdout line
            println!("template {}", template.slug());
            if w.cells > 0 {
                // not-ui-text: machine-read stdout line
                println!("cells {}", w.cells);
            }
            for step in &w.steps {
                // not-ui-text: machine-read stdout line
                println!("step {step}");
            }
            for note in &w.notes {
                eprintln!("{note}");
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

fn load_plugins(folder: Option<&std::path::Path>) -> crate::plugins::Loaded {
    match folder {
        Some(dir) => crate::plugins::load_all(dir),
        None => crate::plugins::load_installed(),
    }
}

/// INT-05: `orion new-case --template plugin:<plugin>/<template>`.
fn new_plugin_case(case: &std::path::Path, name: &str, plugins: Option<&std::path::Path>) -> i32 {
    let loaded = load_plugins(plugins);
    let Some(template) = loaded.template(name) else {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_no_installed_plugin_adds_a", name = name)
        );
        return EXIT_INVALID_INVOCATION;
    };
    match crate::plugins::write_template(case, &template) {
        Ok(w) => {
            // not-ui-text: machine-read stdout line
            println!("template plugin:{}", w.name);
            // not-ui-text: machine-read stdout line
            println!("files {}", w.files);
            for step in &w.steps {
                // not-ui-text: machine-read stdout line
                println!("step {step}");
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-05: `orion plugins` — see `Command::Plugins`.
pub fn plugins(folder: Option<&std::path::Path>) -> i32 {
    let loaded = load_plugins(folder);
    if loaded.plugins.is_empty() && loaded.problems.is_empty() {
        eprintln!("{}", ui_text::tr!("cli.no_plugins_are_installed_put_a"));
    }
    for plugin in &loaded.plugins {
        // not-ui-text: machine-read stdout line
        println!("plugin\t{}\t{}\t{}", plugin.id, plugin.version, plugin.name);
        for t in &plugin.solver_templates {
            // not-ui-text: machine-read stdout line
            println!("solver-template\t{}\t{}", t.name(), t.title);
        }
        for r in &plugin.mesh_recipes {
            // not-ui-text: machine-read stdout line
            println!("mesh-recipe\t{}\t{}", r.name(), r.title);
        }
        for problem in &plugin.problems {
            eprintln!("{}", ui_text::tr!("cli.problem", problem = problem));
        }
    }
    for problem in &loaded.problems {
        eprintln!("{}", ui_text::tr!("cli.problem", problem = problem));
    }
    EXIT_SUCCESS
}

/// INT-05: `orion apply-mesh-recipe` — see `Command::ApplyMeshRecipe`.
pub fn apply_mesh_recipe(
    case: &std::path::Path,
    recipe: &str,
    replace: bool,
    plugins: Option<&std::path::Path>,
) -> i32 {
    let loaded = load_plugins(plugins);
    let Some(found) = loaded.recipe(recipe) else {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_no_installed_plugin_adds_a_2", recipe = recipe)
        );
        return EXIT_INVALID_INVOCATION;
    };
    match crate::plugins::apply_recipe(case, &found, replace) {
        Ok(w) => {
            // not-ui-text: machine-read stdout line
            println!("recipe {}", w.name);
            for step in &w.steps {
                // not-ui-text: machine-read stdout line
                println!("step {step}");
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_6", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-36: `orion pipe-case` — see `Command::PipeCase`.
#[allow(clippy::too_many_arguments)]
pub fn pipe_case(
    case: &std::path::Path,
    diameter: f64,
    length: f64,
    flow_rate: Option<f64>,
    pressure_drop: Option<f64>,
    fluid: Option<&str>,
    density: Option<f64>,
    viscosity: Option<f64>,
    roughness: f64,
    power_law: Option<(f64, f64)>,
    developed_inlet: bool,
    tracer_core: Option<f64>,
) -> i32 {
    use case_writer::pipe::{Fluid, PipeDrive, PipeSpec};
    let fluid = match (fluid, density, viscosity) {
        (_, Some(density_kg_m3), None) if power_law.is_some() => {
            let (k, n) = power_law.unwrap_or_default();
            Fluid::power_law(
                ui_text::tr!("cli.user_power_law_fluid"),
                density_kg_m3,
                k,
                n,
            )
        }
        (_, Some(density_kg_m3), Some(viscosity_pa_s)) => Fluid {
            name: ui_text::tr!("cli.user_fluid").into(),
            density_kg_m3,
            viscosity_pa_s,
            power_law: None,
        },
        (Some("water") | None, _, _) => Fluid::water_20c(),
        (Some("air"), _, _) => Fluid::air_isa(),
        (Some(other), _, _) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_the_fluid_is_not_in_2", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let drive = match (flow_rate, pressure_drop) {
        (Some(q), _) => PipeDrive::FlowRate(q),
        (None, Some(dp)) => PipeDrive::PressureDrop(dp),
        (None, None) => {
            eprintln!("{}", ui_text::tr!("cli.error_give_flow_rate_or_pressure"));
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = PipeSpec {
        diameter_m: diameter,
        length_m: length,
        roughness_m: roughness,
        developed_inlet,
        fluid,
        drive,
    };
    let written = case_writer::pipe::write_pipe_case(case, &spec).and_then(|s| {
        if let Some(core_fraction) = tracer_core {
            let tracer = case_writer::passive_scalar::Tracer {
                core_fraction,
                ..Default::default()
            };
            case_writer::passive_scalar::add_tracer(case, &spec, &tracer)?;
        }
        Ok(s)
    });
    match written {
        Ok(s) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.pipe_case_re_mean_velocity_m",
                    reynolds = format!("{:.0}", s.reynolds),
                    label = s.regime.label(),
                    mean_velocity_m_s = format!("{:.4}", s.mean_velocity_m_s),
                    friction_factor = format!("{:.5}", s.friction_factor),
                    pressure_drop_pa = format!("{:.4}", s.pressure_drop_pa),
                    axial_cells = s.mesh.axial_cells,
                    radial_cells = s.mesh.radial_cells
                )
            );
            for w in &s.warnings {
                eprintln!("{}", ui_text::tr!("cli.warning", w = w));
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-03: `orion gas-properties` — see `Command::GasProperties`.
pub fn gas_properties(
    model: &str,
    temperatures: &[f64],
    energy: &str,
    write: Option<&std::path::Path>,
) -> i32 {
    use case_writer::gas_properties::{air_reference, percent_difference, Energy, GasModel};
    let gas = match model {
        "air-polynomial" => GasModel::air_polynomial(),
        "air-sutherland-fitted" => GasModel::air_sutherland_fitted(),
        "air-sutherland" => GasModel::air_sutherland(),
        "air-constant" => GasModel::air_constant(),
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_gas_model_use_air", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let energy = match energy {
        "enthalpy" => Energy::SensibleEnthalpy,
        "internal" => Energy::SensibleInternalEnergy,
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_energy_variable_use", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    // not-ui-text: machine-read stdout line
    println!("model: {}", gas.name);
    println!("T_K,mu_Pa_s,kappa_W_mK,cp_J_kgK,published_mu_Pa_s,mu_diff_percent,published_kappa_W_mK,kappa_diff_percent");
    for &t in temperatures {
        let (lo, hi) = case_writer::gas_properties::AIR_FIT_RANGE_K;
        if !(lo..=hi).contains(&t) {
            eprintln!(
                "{}",
                ui_text::tr!("cli.warning_k_is_outside_k_where", t = t, lo = lo, hi = hi)
            );
        }
        let (mu, kappa) = (gas.viscosity(t), gas.conductivity(t));
        let reference = air_reference(t);
        let cell = |v: Option<f64>| v.map(|x| format!("{x:.5e}")).unwrap_or_default();
        let diff = |v: Option<f64>| v.map(|x| format!("{x:+.3}")).unwrap_or_default();
        println!(
            "{t},{mu:.5e},{kappa:.5e},{:.2},{},{},{},{}",
            gas.cp(t),
            cell(reference.map(|r| r.0)),
            diff(reference.map(|r| percent_difference(mu, r.0))),
            cell(reference.map(|r| r.1)),
            diff(reference.map(|r| percent_difference(kappa, r.1))),
        );
    }
    let text = match gas.thermophysical_properties(energy) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Some(case) = write {
        let path = case.join("constant").join("thermophysicalProperties");
        let written = std::fs::create_dir_all(case.join("constant"))
            .and_then(|_| std::fs::write(&path, text));
        if let Err(e) = written {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_could_not_write_constant", e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
        eprintln!(
            "{}",
            ui_text::tr!("cli.wrote_constant_thermophysicalproperties")
        );
    }
    EXIT_SUCCESS
}

/// Inputs of `orion transonic-airfoil` that replace the reference case's values.
#[derive(Default)]
pub struct TransonicOverrides {
    pub mach: Option<f64>,
    pub alpha: Option<f64>,
    pub transits: Option<f64>,
    pub sector_cells: Option<u32>,
    pub radial_cells: Option<u32>,
    pub outer_radius: Option<f64>,
}

/// ADV-12: `orion transonic-airfoil` — see `Command::TransonicAirfoil`.
pub fn transonic_airfoil(
    case: &std::path::Path,
    solver: &str,
    report: bool,
    overrides: &TransonicOverrides,
) -> i32 {
    use meshing::transonic_airfoil::{
        case_report, write_transonic_airfoil, TransonicAirfoilSpec, TransonicSolver, REFERENCE_CD,
        REFERENCE_CL,
    };
    let solver = match solver {
        "density-based" => TransonicSolver::DensityBased,
        "pressure-based" => TransonicSolver::PressureBased,
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_solver_use_solver_density", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let mut spec = TransonicAirfoilSpec::reference(solver);
    if let Some(v) = overrides.mach {
        spec.mach = v;
    }
    if let Some(v) = overrides.alpha {
        spec.alpha_deg = v;
    }
    if let Some(v) = overrides.transits {
        spec.transits = v;
    }
    if let Some(v) = overrides.sector_cells {
        spec.mesh.cells_per_sector = v;
    }
    if let Some(v) = overrides.radial_cells {
        spec.mesh.radial_cells = v;
    }
    if let Some(v) = overrides.outer_radius {
        spec.mesh.outer_radius = v * spec.mesh.chord;
    }
    if report {
        return match case_report(case, &spec) {
            Ok((r, coeffs)) => {
                let show = |x: Option<f64>| x.map_or("none".to_string(), |v| format!("{v:.4}"));
                let forces = coeffs.map_or(
                    ui_text::tr!("cli.no_forcecoeffs_output").to_string(),
                    |(cl, cd)| {
                        ui_text::tr!(
                            "cli.cl_reference_cd_reference",
                            cl = format!("{:.4}", cl),
                            REFERENCE_CL = REFERENCE_CL,
                            cd = format!("{:.5}", cd),
                            REFERENCE_CD = REFERENCE_CD
                        )
                    },
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.transonic_airfoil_upper_shock_x_c",
                        application = solver.application(),
                        upper_x_c = show(r.upper_x_c),
                        lower_x_c = show(r.lower_x_c),
                        forces = forces
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_transonic_airfoil(case, &spec) {
        Ok(s) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.transonic_airfoil_u_m_s_cells",
                    application = solver.application(),
                    speed_m_s = format!("{:.2}", s.speed_m_s),
                    cells = s.cells,
                    end_time_s = format!("{:.4e}", s.end_time_s)
                )
            );
            eprintln!("{}", solver.help());
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-09: `orion pulse-case` — see `Command::PulseCase`.
pub fn pulse_case(
    case: &std::path::Path,
    outlet: &str,
    relaxation_length_m: f64,
    report: bool,
) -> i32 {
    use case_writer::acoustic_pulse::{reflection_report, write_pulse_case, PulseSpec};
    use case_writer::compressible_bc::OutletKind;
    let base = PulseSpec::default();
    let outlet = match outlet {
        "non-reflecting" => OutletKind::NonReflecting {
            far_field_pressure_pa: base.pressure_pa,
            far_field_velocity_m_s: [0.0; 3],
            far_field_temperature_k: base.temperature_k,
            relaxation_length_m,
            gamma: base.gamma,
        },
        "fixed-pressure" => OutletKind::FixedPressure {
            pressure_pa: base.pressure_pa,
        },
        "supersonic" => OutletKind::Supersonic,
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_outlet_use_non_reflecting", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let spec = PulseSpec { outlet, ..base };
    if report {
        return match reflection_report(case, &spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.pulse_case_outlet_outgoing_pa_reflected",
                        label = spec.outlet.label(),
                        incident_pa = format!("{:.3}", r.incident_pa),
                        reflected_pa = format!("{:.4}", r.reflected_pa),
                        reflection_percent = format!("{:.3}", r.reflection_percent)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_pulse_case(case, &spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.pulse_case_outlet_speed_of_sound",
                    label = spec.outlet.label(),
                    speed_of_sound = format!("{:.1}", spec.speed_of_sound()),
                    incident_arrival_s = format!("{:.3e}", spec.incident_arrival_s()),
                    reflection_arrival_s = format!("{:.3e}", spec.reflection_arrival_s()),
                    end_time_s = format!("{:.3e}", spec.end_time_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-30: `orion porous-case` — see `Command::PorousCase`.
pub fn porous_case(
    case: &std::path::Path,
    darcy: f64,
    forchheimer: f64,
    zone_length_m: f64,
    screen_k: Option<f64>,
    velocity_m_s: f64,
    report: bool,
) -> i32 {
    use case_writer::porous::{
        measured_drop_pa, write_porous_channel, PorousChannelSpec, PorousZone,
    };
    let base = PorousChannelSpec::default();
    let zone = match screen_k {
        Some(k) => PorousZone::screen("porousZone", k, zone_length_m),
        None => PorousZone::isotropic("porousZone", darcy, forchheimer),
    };
    let spec = PorousChannelSpec {
        zone_start_m: 0.5 - 0.5 * zone_length_m,
        zone_length_m,
        velocity_m_s,
        zone,
        ..base
    };
    let expected = spec.expected_drop_pa();
    if report {
        return match measured_drop_pa(case, &spec) {
            Ok(m) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.porous_case_measured_pa_darcy_forchheimer",
                        m = format!("{:.4}", m),
                        expected = format!("{:.4}", expected),
                        expected2 = format!("{:+.3}", (m - expected) / expected * 100.0)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_porous_channel(case, &spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.porous_case_darcy_forchheimer_pressure",
                    expected = format!("{:.4}", expected)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-17: `orion abl-case` — see `Command::AblCase`.
pub fn abl_case(case: &std::path::Path, abl: case_writer::abl::AblSpec) -> i32 {
    use case_writer::abl::{write_abl_case, AblCaseSpec};
    let spec = AblCaseSpec {
        abl,
        ..AblCaseSpec::default()
    };
    match write_abl_case(case, &spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.abl_case_friction_velocity_m_s",
                    u_star = format!("{:.4}", abl.u_star()),
                    k = format!("{:.4}", abl.k())
                )
            );
            println!("z_m,U_m_s,epsilon_m2_s3");
            for z in [2.0, 5.0, 10.0, 20.0, 40.0, 70.0, 100.0, 150.0, 250.0, 400.0] {
                println!("{z},{:.4},{:.5e}", abl.velocity(z), abl.epsilon(z));
            }
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-29: `orion heated-plate` — see `Command::HeatedPlate`.
pub fn heated_plate(
    case: &std::path::Path,
    spec: &case_writer::heated_plate::HeatedPlateSpec,
    report: bool,
) -> i32 {
    use case_writer::heated_plate::{plate_temperatures, write_heated_plate};
    let (sa, ba) = (
        spec.surface_temperature_k(),
        spec.heated_face_temperature_k(),
    );
    if report {
        return match plate_temperatures(case, &spec.iterations.to_string()) {
            Ok((s, b)) => {
                let tc = spec.cold_temperature_k;
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.heated_plate_surface_k_analytic_k",
                        s = format!("{:.3}", s),
                        sa = format!("{:.3}", sa),
                        tc = format!("{:+.3}", (s - sa) / (sa - tc) * 100.0),
                        b = format!("{:.3}", b),
                        ba = format!("{:.3}", ba),
                        tc2 = format!("{:+.3}", (b - ba) / (ba - tc) * 100.0)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_heated_plate(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.heated_plate_analytic_surface_k_heated",
                    sa = format!("{:.3}", sa),
                    ba = format!("{:.3}", ba)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-04: `orion hypersonic-plate` — see `Command::HypersonicPlate`.
pub fn hypersonic_plate(
    case: &std::path::Path,
    spec: &case_writer::hypersonic_plate::HypersonicPlateSpec,
    report: bool,
) -> i32 {
    use case_writer::hypersonic_plate::{
        eckert, heat_flux_stations, mean_error_percent, write_hypersonic_plate,
    };
    if report {
        let time = match latest_time_folder(case) {
            Some(t) => t,
            None => {
                eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved"));
                return EXIT_OPERATIONAL_FAILURE;
            }
        };
        return match heat_flux_stations(case, &time, spec) {
            Ok(stations) => {
                for k in [0.25, 0.5, 0.75, 1.0] {
                    let x = k * spec.plate_length_m;
                    if let Some(st) = stations
                        .iter()
                        .min_by(|a, b| (a.x_m - x).abs().total_cmp(&(b.x_m - x).abs()))
                    {
                        println!(
                            "{}",
                            ui_text::tr!(
                                "cli.hypersonic_plate_x_m_heat_flux",
                                x_m = format!("{:.4}", st.x_m),
                                q_w_m2 = format!("{:.0}", st.q_w_m2),
                                eckert_q_w_m2 = format!("{:.0}", st.eckert_q_w_m2),
                                error_percent = format!("{:+.1}", st.error_percent()),
                                stanton = format!("{:.3e}", st.stanton),
                                eckert_stanton = format!("{:.3e}", st.eckert_stanton)
                            )
                        );
                    }
                }
                let mean = mean_error_percent(&stations, spec, 0.3);
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.hypersonic_plate_mean_absolute_heat_flux",
                        m = mean.map_or("none".to_string(), |m| ui_text::tr!(
                            "cli.percent",
                            m = format!("{:.1}", m)
                        ))
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_hypersonic_plate(case, spec) {
        Ok(()) => {
            let e = eckert(spec, spec.plate_length_m);
            println!(
                "{}",
                ui_text::tr!(
                    "cli.hypersonic_plate_u_m_s_end",
                    speed_m_s = format!("{:.1}", spec.speed_m_s()),
                    end_time_s = format!("{:.4e}", spec.end_time_s()),
                    heat_flux_w_m2 = format!("{:.0}", e.heat_flux_w_m2),
                    t_ref_k = format!("{:.0}", e.t_ref_k)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// The newest numeric time folder of a case, as its folder name.
fn latest_time_folder(case: &std::path::Path) -> Option<String> {
    std::fs::read_dir(case)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.parse::<f64>().ok().map(|t| (t, n))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, n)| n)
}

/// ADV-06: `orion wedge-shock` — see `Command::WedgeShock`.
pub fn wedge_shock(
    case: &std::path::Path,
    spec: &meshing::wedge_shock::WedgeSpec,
    report: bool,
) -> i32 {
    use meshing::wedge_shock::{case_report, write_wedge};
    if report {
        let Some(time) = latest_time_folder(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match (spec.theory(), case_report(case, &time, spec)) {
            (Some((beta, ratio)), Ok(r)) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.wedge_shock_shock_angle_degrees_theory",
                        angle_deg = format!("{:.2}", r.angle_deg),
                        beta = format!("{:.2}", beta),
                        beta2 = format!("{:+.2}", r.angle_deg - beta),
                        pressure_ratio = format!("{:.3}", r.pressure_ratio),
                        ratio = format!("{:.3}", ratio),
                        ratio2 = format!("{:+.1}", (r.pressure_ratio / ratio - 1.0) * 100.0)
                    )
                );
                EXIT_SUCCESS
            }
            (_, Err(e)) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
            (None, _) => {
                eprintln!("{}", ui_text::tr!("cli.error_the_ramp_angle_has_no"));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_wedge(case, spec) {
        Ok(()) => {
            let (beta, ratio) = spec.theory().unwrap_or((f64::NAN, f64::NAN));
            println!(
                "{}",
                ui_text::tr!(
                    "cli.wedge_shock_u_m_s_end",
                    speed_m_s = format!("{:.1}", spec.speed_m_s()),
                    end_time_s = format!("{:.4e}", spec.end_time_s()),
                    beta = format!("{:.2}", beta),
                    ratio = format!("{:.3}", ratio)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// The arguments of `orion rotor-sweep` after parsing.
pub struct RotorSweepArgs<'a> {
    pub base: &'a std::path::Path,
    pub out: &'a std::path::Path,
    pub sweep: run_control::rotor_sweep::RotorSweep,
    pub report: bool,
    pub patches: &'a [String],
    pub axis: [f64; 3],
    pub origin: [f64; 3],
    pub density: f64,
}

/// ADV-23: `orion rotor-sweep` — see `Command::RotorSweep`.
pub fn rotor_sweep(a: &RotorSweepArgs) -> i32 {
    use run_control::rotor_sweep::{curve, curve_csv, curve_svg, generate};
    if a.report {
        if a.patches.is_empty() {
            eprintln!("{}", ui_text::tr!("cli.error_name_the_blade_patches_with"));
            return EXIT_INVALID_INVOCATION;
        }
        return match curve(a.out, &a.sweep, a.patches, a.origin, a.axis, a.density) {
            Ok(points) => {
                let csv = a.out.join("rotor-curve.csv");
                let svg = a.out.join("rotor-curve.svg");
                if let Err(e) = std::fs::write(&csv, curve_csv(a.sweep.kind, &points))
                    .and_then(|()| std::fs::write(&svg, curve_svg(a.sweep.kind, &points)))
                {
                    eprintln!(
                        "{}",
                        ui_text::tr!("cli.error_could_not_write_the_curve", kind = e.kind())
                    );
                    return EXIT_OPERATIONAL_FAILURE;
                }
                for p in &points {
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.ct_cp_figure_of_merit",
                            case = p.case,
                            label = a.sweep.kind.label(),
                            value = p.value,
                            thrust_coefficient =
                                format!("{:.6e}", p.performance.thrust_coefficient),
                            power_coefficient = format!("{:.6e}", p.performance.power_coefficient),
                            figure_of_merit = format!("{:.4}", p.performance.figure_of_merit)
                        )
                    );
                }
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.rotor_sweep_points_written_to_rotor",
                        points = points.len()
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match generate(a.base, a.out, &a.sweep) {
        Ok(cases) => {
            for (dir, c) in &cases {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.rotor_sweep_omega_rad_s_speed",
                        into_owned = dir
                            .file_name()
                            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                        value = c.value,
                        omega_rad_s = format!("{:.4}", c.omega_rad_s),
                        speed_m_s = format!("{:.4}", c.speed_m_s)
                    )
                );
            }
            println!(
                "{}",
                ui_text::tr!("cli.rotor_sweep_cases_written", cases = cases.len())
            );
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-18: `orion rotor-performance` — see `Command::RotorPerformance`.
pub fn rotor_performance(
    case: &std::path::Path,
    patches: &[String],
    origin: [f64; 3],
    rotor: &post_processing::rotor_performance::RotorSetup,
) -> i32 {
    use post_processing::rotor_performance::{case_performance, report_rows};
    match case_performance(case, patches, origin, rotor) {
        Ok(p) => {
            for (label, unit, value) in report_rows(&p) {
                if unit.is_empty() {
                    println!("{label}: {value:.6e}");
                } else {
                    println!("{label}: {value:.6e} {unit}");
                }
            }
            println!(
                "{}",
                ui_text::tr!(
                    "cli.advance_ratio_propeller_ct_cp_efficiency",
                    advance_ratio = format!("{:.4}", p.advance_ratio),
                    propeller_ct = format!("{:.6e}", p.propeller_ct),
                    propeller_cp = format!("{:.6e}", p.propeller_cp),
                    efficiency = format!("{:.4}", p.efficiency)
                )
            );
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-24: `orion fan-curve` — see `Command::FanCurve`.
pub fn fan_curve(
    cases: &[std::path::PathBuf],
    inlet: &str,
    outlet: &str,
    density: f64,
    reference: Option<&str>,
    out: &std::path::Path,
) -> i32 {
    use run_control::fan_curve::{
        compare, curve_csv, curve_svg, parse_reference, point, FAN_01_CSV,
    };
    let reference = match reference {
        None => None,
        Some("fan-01") => parse_reference(FAN_01_CSV).ok(),
        Some(file) => match std::fs::read_to_string(file)
            .map_err(|e| ui_text::tr!("cli.the_reference_curve_file_could_not", kind = e.kind()))
            .and_then(|t| parse_reference(&t))
        {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                return EXIT_INVALID_INVOCATION;
            }
        },
    };
    let mut points = Vec::new();
    for case in cases {
        let label = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match point(case, &label, inlet, outlet, density, true) {
            Ok(p) => points.push(p),
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error_7", label = label, e = e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    points.sort_by(|a, b| a.flow_m3_s.total_cmp(&b.flow_m3_s));
    for p in &points {
        println!(
            "{}",
            ui_text::tr!(
                "cli.fan_curve_flow_m3_s_total",
                case = p.case,
                flow_m3_s = format!("{:.4}", p.flow_m3_s),
                total_rise_pa = format!("{:.3}", p.total_rise_pa),
                static_rise_pa = format!("{:.3}", p.static_rise_pa),
                total_to_static_rise_pa = format!("{:.3}", p.total_to_static_rise_pa)
            )
        );
    }
    let written = std::fs::create_dir_all(out)
        .and_then(|()| std::fs::write(out.join("fan-curve.csv"), curve_csv(&points)))
        .and_then(|()| {
            std::fs::write(
                out.join("fan-curve.svg"),
                curve_svg(&points, reference.as_deref()),
            )
        });
    if let Err(e) = written {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_the_curve_files_could_not", kind = e.kind())
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{}", ui_text::tr!("cli.fan_curve_wrote_fan_curve_csv"));
    if let Some(r) = &reference {
        match compare(&points, r) {
            Ok(c) => {
                for d in &c.rows {
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.fan_curve_flow_m3_s_computed",
                            flow_m3_s = format!("{:.4}", d.flow_m3_s),
                            computed_pa = format!("{:.2}", d.computed_pa),
                            reference_pa = format!("{:.2}", d.reference_pa),
                            percent = format!("{:+.1}", d.percent)
                        )
                    );
                }
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.fan_curve_largest_deviation_percent_over",
                        max_abs_percent = format!("{:.1}", c.max_abs_percent),
                        rows = c.rows.len()
                    )
                );
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    EXIT_SUCCESS
}

/// ADV-21: `orion multi-rotor` — see `Command::MultiRotor`.
pub fn multi_rotor(
    case: &std::path::Path,
    spec: &meshing::multi_rotor::MultiRotorSpec,
    report: bool,
) -> i32 {
    use meshing::multi_rotor::{case_report, write_multi_rotor};
    if report {
        return match case_report(case, spec) {
            Ok(rows) => {
                for r in &rows {
                    let p = &r.performance;
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.multi_rotor_rotor_at_rpm_revolutions",
                            r = r.name,
                            rpm = format!("{:.0}", r.rpm),
                            revolutions = format!("{:.2}", r.revolutions),
                            thrust_n = format!("{:.4}", p.thrust_n),
                            torque_nm = format!("{:.5}", p.torque_nm),
                            power_w = format!("{:.3}", p.power_w),
                            thrust_coefficient = format!("{:.4e}", p.thrust_coefficient),
                            power_coefficient = format!("{:.4e}", p.power_coefficient)
                        )
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_multi_rotor(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.multi_rotor_rotors_run_time_s",
                    rotors = spec.rotors.len(),
                    end_time_s = format!("{:.4}", spec.end_time_s()),
                    revolutions = spec.revolutions,
                    slowest_rpm = format!("{:.0}", spec.slowest_rpm())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-18: `orion hover-rotor` — see `Command::HoverRotor`.
pub fn hover_rotor(
    case: &std::path::Path,
    spec: &meshing::hover_rotor::HoverSpec,
    report: bool,
) -> i32 {
    use meshing::hover_rotor::{
        compare_althoff_cq, compare_ct, write_case, ALTHOFF_CQ_TOLERANCE, REFERENCE_CT,
        REFERENCE_TOLERANCE,
    };
    use post_processing::rotor_performance::{case_performance, report_rows, RotorSetup};
    let althoff = spec.blades == 4 && spec.taper_start < 1.0;
    if report {
        let rotor = RotorSetup {
            radius_m: spec.radius_m,
            omega_rad_s: spec.omega_rad_s(),
            axis: [0.0, 0.0, 1.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: spec.air_density_kg_m3,
        };
        let patches: Vec<String> = (1..=spec.blades).map(|k| format!("blade{k}")).collect();
        return match case_performance(case, &patches, [0.0; 3], &rotor) {
            Ok(p) => {
                for (label, unit, value) in report_rows(&p) {
                    if unit.is_empty() {
                        println!("{label}: {value:.6e}");
                    } else {
                        println!("{label}: {value:.6e} {unit}");
                    }
                }
                let reference = meshing::hover_rotor::HoverSpec::default();
                if althoff {
                    let c = compare_althoff_cq(p.thrust_coefficient, p.power_coefficient);
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.hover_rotor_cq_against_the_measured",
                            cq = format!("{:.4e}", c.cq),
                            reference_cq = format!("{:.4e}", c.reference_cq),
                            ct = format!("{:.5}", c.ct),
                            error_percent = format!("{:+.2}", c.error_percent),
                            value = format!("{:.1}", 100.0 * ALTHOFF_CQ_TOLERANCE),
                            error_over_tolerance = format!("{:.2}", c.error_over_tolerance)
                        )
                    );
                } else if (spec.collective_deg - reference.collective_deg).abs() < 1e-9
                    && (spec.rpm / reference.rpm - 1.0).abs() < 0.2
                {
                    let c = compare_ct(p.thrust_coefficient);
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.hover_rotor_ct_against_the_published",
                            measured_ct = format!("{:.5}", c.measured_ct),
                            REFERENCE_CT = REFERENCE_CT,
                            error_percent = format!("{:+.2}", c.error_percent),
                            value = format!("{:.1}", 100.0 * REFERENCE_TOLERANCE),
                            error_over_tolerance = format!("{:.2}", c.error_over_tolerance)
                        )
                    );
                } else {
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.hover_rotor_the_published_thrust",
                            collective_deg = spec.collective_deg
                        )
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_case(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.hover_rotor_tip_speed_m_s",
                    tip_speed_m_s = format!("{:.1}", spec.tip_speed_m_s()),
                    thrust_unit_n = format!("{:.1}", REFERENCE_CT * spec.thrust_unit_n()),
                    surface_cell_m = format!("{:.4}", spec.surface_cell_m())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-07: `orion blunt-body CASE --shock-fit-from SOLVED` — the shock-fitting aid.
fn shock_fit_write(
    case: &std::path::Path,
    flow: &meshing::blunt_body::BluntSpec,
    solved: &std::path::Path,
) -> i32 {
    use meshing::shock_fit::{
        case_spec, detect_shock_curve, write_fitted_blunt_body, ShockFitSpec,
    };
    let fail = |e: String| {
        eprintln!("{}", ui_text::tr!("cli.error", e = e));
        EXIT_OPERATIONAL_FAILURE
    };
    let coarse = match case_spec(solved, flow) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let Some(time) = latest_time_folder(solved) else {
        return fail(ui_text::tr!("cli.the_solved_case_has_no_time").into());
    };
    let read = |f: &str| {
        std::fs::read_to_string(solved.join(&time).join(f)).map_err(|e| {
            ui_text::tr!(
                "cli.could_not_read_of_the_solved",
                time = time,
                f = f,
                kind = e.kind()
            )
        })
    };
    let curve = read("C")
        .and_then(|c| meshing::transonic_airfoil::internal_vectors(&c))
        .and_then(|c| {
            let p = meshing::transonic_airfoil::internal_scalars(&read("p")?)?;
            detect_shock_curve(coarse.tangential_cells as usize, &c, &p, coarse.pressure_pa)
        });
    let curve = match curve {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let fit = ShockFitSpec::for_coarse(&coarse);
    match write_fitted_blunt_body(case, flow, &curve, &fit) {
        Ok(mesh) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.shock_fit_mesh_fitted_to_the",
                    tangential_cells = mesh.tangential_cells,
                    radial_cells = mesh.radial_cells[0],
                    radial_cells2 = mesh.radial_cells[1],
                    radial_cells3 = mesh.radial_cells[2],
                    band_half_width_cells = fit.band_half_width_cells,
                    cells = mesh.cells()
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-07: `orion blunt-body FITTED --report --compare REFINED`.
fn shock_fit_compare(
    case: &std::path::Path,
    flow: &meshing::blunt_body::BluntSpec,
    refined: &std::path::Path,
) -> i32 {
    use meshing::shock_fit::{
        case_spec, read_shock_region, AidComparison, ShockCurve, ShockFitSpec, CURVE_FILE,
        REQUIRED_REDUCTION_PERCENT, SAME_THICKNESS_PERCENT,
    };
    let run = || -> Result<AidComparison, String> {
        let curve = ShockCurve::from_text(
            &std::fs::read_to_string(case.join(CURVE_FILE)).map_err(|e| {
                ui_text::tr!(
                    "cli.could_not_read_compare_a_case",
                    CURVE_FILE = CURVE_FILE,
                    kind = e.kind()
                )
            })?,
        )?;
        let w = ShockFitSpec::for_coarse(flow).band_half_width_cells;
        let side = |dir: &std::path::Path| -> Result<_, String> {
            let spec = case_spec(dir, flow)?;
            let time =
                latest_time_folder(dir).ok_or(ui_text::tr!("cli.a_case_has_no_solved_time"))?;
            read_shock_region(dir, &time, &spec, &curve, w)
        };
        Ok(AidComparison {
            before: side(refined)?,
            after: side(case)?,
        })
    };
    match run() {
        Ok(c) => {
            let r = flow.radius_m;
            println!(
                "{}",
                ui_text::tr!(
                    "cli.shock_fit_shock_region_cells_refined",
                    cells_in_region = c.before.cells_in_region,
                    cells_in_region2 = c.after.cells_in_region,
                    reduction_percent = format!("{:.1}", c.reduction_percent()),
                    REQUIRED_REDUCTION_PERCENT = REQUIRED_REDUCTION_PERCENT
                )
            );
            println!(
                "{}",
                ui_text::tr!(
                    "cli.shock_fit_stagnation_line_shock_thickness",
                    r = format!("{:.5}", c.before.thickness_m / r),
                    r2 = format!("{:.5}", c.after.thickness_m / r),
                    thickness_change_percent = format!("{:+.1}", c.thickness_change_percent()),
                    SAME_THICKNESS_PERCENT = SAME_THICKNESS_PERCENT,
                    r3 = format!("{:.4}", c.before.standoff_m / r),
                    r4 = format!("{:.4}", c.after.standoff_m / r)
                )
            );
            println!(
                "{}",
                ui_text::tr!(
                    "cli.shock_fit",
                    tr = if c.passes() {
                        ui_text::tr!("cli.pass_fewer_cells_in_the_shock")
                    } else {
                        ui_text::tr!("cli.not_met")
                    }
                )
            );
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-31: `orion pulsating-sphere` — see `Command::PulsatingSphere`.
pub fn pulsating_sphere(
    case: &std::path::Path,
    spec: &meshing::pulsating_sphere::PulsatingSpec,
    report: bool,
) -> i32 {
    use meshing::pulsating_sphere::{sphere_report, write_pulsating_sphere, TOLERANCE_PERCENT};
    if report {
        return match sphere_report(case, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.pulsating_sphere_far_field_pressure",
                        fwh_amplitude_pa = format!("{:.5}", r.fwh_amplitude_pa),
                        observer_m = format!("{:.2}", r.observer_m),
                        analytic_amplitude_pa = format!("{:.5}", r.analytic_amplitude_pa),
                        error_percent = format!("{:+.2}", r.error_percent()),
                        TOLERANCE_PERCENT = TOLERANCE_PERCENT,
                        phase_error_rad = format!("{:+.4}", r.phase_error_rad)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.pulsating_sphere_surface_pressure",
                        surface_error_percent = format!("{:+.2}", r.surface_error_percent),
                        samples = r.samples,
                        tr = if r.passes() {
                            "pass"
                        } else {
                            ui_text::tr!("cli.not_met")
                        }
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_pulsating_sphere(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.pulsating_sphere_hz_ka_time_step",
                    frequency_hz = format!("{:.1}", spec.frequency_hz()),
                    ka = spec.ka,
                    time_step_s = format!("{:.4e}", spec.time_step_s()),
                    end_time_s = format!("{:.4e}", spec.end_time_s()),
                    cells_per_wavelength = format!("{:.0}", spec.cells_per_wavelength()),
                    radius_m = format!(
                        "{:.5}",
                        spec.analytic_amplitude_pa(spec.observer_radii * spec.radius_m)
                    ),
                    observer_radii = spec.observer_radii
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-28: `orion fsi-flap` — see `Command::FsiFlap`.
pub fn fsi_flap(case: &std::path::Path, spec: &meshing::fsi_flap::FlapSpec, report: bool) -> i32 {
    use meshing::fsi_flap::{
        flap_report, write_flap_case, REFERENCE_PEAK_M, REFERENCE_PEAK_TIME_S, TOLERANCE_PERCENT,
    };
    if report {
        return match flap_report(case) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.fsi_flap_flap_tip_first_swing",
                        peak_m = format!("{:.5}", r.peak_m),
                        peak_time_s = format!("{:.2}", r.peak_time_s),
                        REFERENCE_PEAK_M = REFERENCE_PEAK_M,
                        REFERENCE_PEAK_TIME_S = REFERENCE_PEAK_TIME_S,
                        error_percent = format!("{:+.2}", r.error_percent()),
                        TOLERANCE_PERCENT = TOLERANCE_PERCENT,
                        tr = if r.passes() {
                            "pass"
                        } else {
                            ui_text::tr!("cli.not_met")
                        }
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.fsi_flap_coupling_windows_to_s",
                        windows = r.windows,
                        end_time_s = format!("{:.2}", r.end_time_s)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_flap_case(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.fsi_flap_coupled_case_written_s",
                    end_time_s = spec.end_time_s,
                    time_window_s = spec.time_window_s
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-26: `orion store-separation` — see `Command::StoreSeparation`.
pub fn store_separation(
    case: &std::path::Path,
    spec: &meshing::store_separation::StoreSpec,
    release: bool,
    report: bool,
) -> i32 {
    use meshing::store_separation::{
        describe, start_release, store_report, write_store_case, ReleaseStep, TOLERANCE_PERCENT,
    };
    if report {
        return match store_report(case) {
            Ok(r) => {
                println!("{}", ui_text::tr!("cli.store_separation_time_s_centre_of"));
                for p in &r.points {
                    println!(
                        "{:.2}  {:+.2} {:+.2} {:+.2}  {:+.2} {:+.2} {:+.2}   {:+.2} {:+.2} {:+.2}  {:+.2} {:+.2} {:+.2}   {:.3}",
                        p.time_s,
                        p.computed[0], p.computed[1], p.computed[2], p.computed[3], p.computed[4], p.computed[5],
                        p.published[0], p.published[1], p.published[2], p.published[3], p.published[4], p.published[5],
                        p.miss_ft
                    );
                }
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.store_separation_largest_path_miss",
                        path_error_percent = format!("{:.2}", r.path_error_percent),
                        travel_ft = format!("{:.2}", r.travel_ft),
                        TOLERANCE_PERCENT = TOLERANCE_PERCENT,
                        tr = if r.passes() {
                            "pass"
                        } else {
                            ui_text::tr!("cli.not_met")
                        },
                        gravity_only_error_percent = format!("{:.1}", r.gravity_only_error_percent)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if release {
        return match start_release(case) {
            Ok(ReleaseStep::SecondOrderSettle) => {
                println!(
                    "{}",
                    ui_text::tr!("cli.store_separation_first_settling_part_done")
                );
                EXIT_SUCCESS
            }
            Ok(ReleaseStep::Released(s)) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.store_separation_store_released_at_s",
                        start_time_s = s.start_time_s,
                        end_time_s = s.end_time_s
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_store_case(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!("cli.store_separation_run_blockmesh", spec = describe(spec))
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-01: `orion blunt-body` — see `Command::BluntBody`.
pub fn blunt_body(
    case: &std::path::Path,
    spec: &meshing::blunt_body::BluntSpec,
    report: bool,
    shock_fit_from: Option<&std::path::Path>,
    compare: Option<&std::path::Path>,
) -> i32 {
    use meshing::blunt_body::{billig_cylinder_standoff, case_report, write_blunt_body};
    if let Some(solved) = shock_fit_from {
        return shock_fit_write(case, spec, solved);
    }
    if report {
        if let Some(refined) = compare {
            return shock_fit_compare(case, spec, refined);
        }
        // A fitted case reads back with its own cell counts.
        let fitted;
        let spec = if case.join(meshing::shock_fit::FIT_FILE).exists() {
            match meshing::shock_fit::case_spec(case, spec) {
                Ok(s) => {
                    fitted = s;
                    &fitted
                }
                Err(e) => {
                    eprintln!("{}", ui_text::tr!("cli.error", e = e));
                    return EXIT_OPERATIONAL_FAILURE;
                }
            }
        } else {
            spec
        };
        let Some(time) = latest_time_folder(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match case_report(case, &time, spec) {
            Ok(r) => {
                let billig = billig_cylinder_standoff(spec.mach);
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.blunt_body_stand_off_radii_billig",
                        standoff_radii = format!("{:.4}", r.standoff_radii),
                        billig = format!("{:.4}", billig),
                        billig2 = format!("{:+.1}", (r.standoff_radii / billig - 1.0) * 100.0),
                        density_ratio = format!("{:.2}", r.density_ratio)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.blunt_body_carbuncles_flux",
                        carbuncles = r.carbuncles,
                        keyword = spec.flux.keyword()
                    )
                );
                if r.carbuncles > 0 {
                    eprintln!(
                        "{}",
                        ui_text::tr!(
                            "cli.warning_2",
                            flux = meshing::blunt_body::carbuncle_advice(spec.flux)
                        )
                    );
                }
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_blunt_body(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.blunt_body_u_m_s_end",
                    speed_m_s = format!("{:.1}", spec.speed_m_s()),
                    end_time_s = format!("{:.4e}", spec.end_time_s()),
                    mach = format!("{:.4}", billig_cylinder_standoff(spec.mach))
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-14: `orion flat-plate` — see `Command::FlatPlate`.
pub fn flat_plate(
    case: &std::path::Path,
    spec: &meshing::flat_plate_transition::PlateSpec,
    report: bool,
) -> i32 {
    use meshing::flat_plate_transition::{
        case_report, solved_time, write_plate, T3A_EXPERIMENT_X_M,
    };
    if report {
        let Ok(time) = solved_time(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved_2"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match case_report(case, &time, spec) {
            Ok(r) => {
                let at = |v: Option<f64>| {
                    v.map_or(ui_text::tr!("cli.not_reached").to_string(), |x| {
                        format!("{x:.3} m")
                    })
                };
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.flat_plate_transition_at_x_m",
                        x_transition_m = format!("{:.3}", r.x_transition_m),
                        re_theta_at_transition = format!("{:.0}", r.re_theta_at_transition),
                        tu_at_transition_percent = format!("{:.2}", r.tu_at_transition_percent)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.flat_plate_mayle_correlation_percent",
                        x_mayle_m = at(r.x_mayle_m),
                        e = r
                            .error_percent()
                            .map_or("no".to_string(), |e| format!("{e:+.1}")),
                        x_langtry_menter_m = at(r.x_langtry_menter_m),
                        x_abu_ghannam_shaw_m = at(r.x_abu_ghannam_shaw_m)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.flat_plate_t3a_experiment_m_percent",
                        T3A_EXPERIMENT_X_M = format!("{:.3}", T3A_EXPERIMENT_X_M),
                        experiment_error_percent = format!("{:+.1}", r.experiment_error_percent())
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_plate(case, spec) {
        Ok(()) => {
            let (na, nb) = spec.cells_x();
            println!(
                "{}",
                ui_text::tr!(
                    "cli.flat_plate_cells_inlet_k_m2",
                    ny = (na + nb) * spec.ny,
                    k_inlet = format!("{:.4e}", spec.k_inlet()),
                    omega_inlet = format!("{:.1}", spec.omega_inlet()),
                    reynolds_length = format!("{:.3e}", spec.reynolds_length())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-20: `orion actuator-disk --wind-tunnel --blade-element` — the blade-element rotor.
pub fn wind_tunnel_rotor(
    case: &std::path::Path,
    spec: &meshing::wind_tunnel_rotor::TunnelRotorSpec,
    report: bool,
) -> i32 {
    use meshing::wind_tunnel_rotor::{wake_report, write_case};
    use meshing::wind_tunnel_wake::{TOLERANCE_PERCENT, WAKE_DISTANCE_DIAMETERS};
    if report {
        let Ok(time) = meshing::actuator_disk::solved_time(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved_3"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match wake_report(case, &time, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.actuator_disk_blade_element_rotor_wake",
                        WAKE_DISTANCE_DIAMETERS = WAKE_DISTANCE_DIAMETERS,
                        plane_x_m = format!("{:.3}", r.plane_x_m),
                        sim_disk_mean = format!("{:.4}", r.sim_disk_mean),
                        measured_disk_mean = format!("{:.4}", r.measured_disk_mean),
                        sim_disk_mean2 = format!("{:.4}", 1.0 - r.sim_disk_mean),
                        measured_disk_mean2 = format!("{:.4}", 1.0 - r.measured_disk_mean),
                        deficit_error_percent = format!("{:+.1}", r.deficit_error_percent()),
                        TOLERANCE_PERCENT = TOLERANCE_PERCENT,
                        error_over_tolerance = format!("{:.2}", r.error_over_tolerance())
                    )
                );
                let rows: Vec<String> = r
                    .profile
                    .iter()
                    .map(|(mm, sim, exp)| {
                        ui_text::tr!(
                            "cli.mm_against",
                            mm = format!("{:.0}", mm),
                            sim = format!("{:.3}", sim),
                            exp = format!("{:.3}", exp)
                        )
                    })
                    .collect();
                println!(
                    "{}",
                    ui_text::tr!("cli.actuator_disk_u_u_by_radius", rows = rows.join("; "))
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_case(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.actuator_disk_blade_element_rotor_at",
                    rpm = format!("{:.0}", spec.rpm()),
                    target_thrust = format!("{:.2}", spec.target_thrust()),
                    wind_tunnel_wake = meshing::wind_tunnel_wake::MEASURED_CT,
                    cell_m = spec.cell_m
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-19: `orion actuator-disk` — see `Command::ActuatorDisk`.
pub fn actuator_disk(
    case: &std::path::Path,
    spec: &meshing::actuator_disk::DiskSpec,
    report: bool,
) -> i32 {
    use meshing::actuator_disk::{case_report, solved_time, write_disk};
    if report {
        let Ok(time) = solved_time(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved_2"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        if spec.turbulence_intensity.is_some() {
            return match meshing::wind_tunnel_wake::wake_report(case, &time, spec) {
                Ok(r) => {
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.actuator_disk_wake_diameters_behind_the",
                            wind_tunnel_wake = meshing::wind_tunnel_wake::WAKE_DISTANCE_DIAMETERS,
                            plane_x_m = format!("{:.3}", r.plane_x_m),
                            sim_disk_mean = format!("{:.4}", r.sim_disk_mean),
                            measured_disk_mean = format!("{:.4}", r.measured_disk_mean),
                            sim_disk_mean2 = format!("{:.4}", 1.0 - r.sim_disk_mean),
                            measured_disk_mean2 = format!("{:.4}", 1.0 - r.measured_disk_mean),
                            deficit_error_percent = format!("{:+.1}", r.deficit_error_percent()),
                            wind_tunnel_wake2 = meshing::wind_tunnel_wake::TOLERANCE_PERCENT,
                            error_over_tolerance = format!("{:.2}", r.error_over_tolerance())
                        )
                    );
                    let rows: Vec<String> = r
                        .profile
                        .iter()
                        .map(|(mm, sim, exp)| {
                            ui_text::tr!(
                                "cli.mm_against",
                                mm = format!("{:.0}", mm),
                                sim = format!("{:.3}", sim),
                                exp = format!("{:.3}", exp)
                            )
                        })
                        .collect();
                    println!(
                        "{}",
                        ui_text::tr!("cli.actuator_disk_u_u_by_radius", rows = rows.join("; "))
                    );
                    EXIT_SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", ui_text::tr!("cli.error", e = e));
                    EXIT_OPERATIONAL_FAILURE
                }
            };
        }
        return match case_report(case, &time, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.actuator_disk_thrust_against_the_set",
                        t = format!(
                            "{:.2}",
                            r.thrust_by_plane
                                .iter()
                                .find(|(d, _)| (*d - 1.0).abs() < 1e-9)
                                .map_or(f64::NAN, |(_, t)| *t)
                        ),
                        set_thrust = format!("{:.2}", r.set_thrust),
                        thrust_error_percent = format!("{:+.2}", r.thrust_error_percent())
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.actuator_disk_velocity_through_the_disk",
                        disk_velocity_ratio = format!("{:.3}", r.disk_velocity_ratio),
                        disk_velocity_m_s = format!("{:.2}", spec.disk_velocity_m_s())
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_disk(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.actuator_disk_ct_induction_set_thrust",
                    thrust_coefficient = spec.thrust_coefficient,
                    induction = format!("{:.3}", spec.induction()),
                    set_thrust = format!("{:.2}", spec.set_thrust()),
                    disk_velocity_m_s = format!("{:.2}", spec.disk_velocity_m_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-19: `orion actuator-line` — see `Command::ActuatorLine`.
pub fn actuator_line(
    case: &std::path::Path,
    spec: &meshing::actuator_line::LineSpec,
    report: bool,
) -> i32 {
    use meshing::actuator_line::{case_report, solved_time, write_line};
    if report {
        return match solved_time(case).and_then(|t| case_report(case, &t, spec)) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.actuator_line_downwash_at_the_line",
                        line_downwash = format!("{:.4}", r.line_downwash),
                        theory_downwash = format!("{:.4}", r.theory_downwash),
                        error_percent = format!("{:+.2}", r.error_percent()),
                        spread = format!("{:.1}", 100.0 * r.spread),
                        stations = r.stations
                    )
                );
                let others: Vec<String> = r
                    .by_distance
                    .iter()
                    .map(|(d, w)| {
                        ui_text::tr!(
                            "cli.m_s_at_m_percent",
                            w = format!("{:.4}", w),
                            d = d,
                            theory_downwash =
                                format!("{:+.1}", 100.0 * (w / r.theory_downwash - 1.0))
                        )
                    })
                    .collect();
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.actuator_line_the_same_mean_at",
                        others = others.join(", ")
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_line(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.actuator_line_columns_of_cells_carry",
                    columns = spec.columns(),
                    lift_over_rho = spec.lift_over_rho,
                    downwash_at_line = format!("{:.4}", spec.downwash_at_line())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-10: `orion ramp-inlet` — see `Command::RampInlet`.
pub fn ramp_inlet(
    case: &std::path::Path,
    spec: &meshing::ramp_inlet::RampSpec,
    report: bool,
) -> i32 {
    use meshing::ramp_inlet::{case_report, solved_time, write_ramp_inlet};
    if report {
        return match solved_time(case).and_then(|t| case_report(case, &t, spec)) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.ramp_inlet_face_at_x_m",
                        plane_position = format!("{:.4}", r.measured.plane_position),
                        y_lo_m = format!("{:.4}", r.face.y_lo_m),
                        y_hi_m = format!("{:.4}", r.face.y_hi_m),
                        cells = r.measured.cells
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.ramp_inlet_total_pressure_recovery",
                        recovery = format!("{:.4}", r.measured.recovery),
                        recovery2 = format!("{:.4}", r.theory.recovery),
                        recovery_error_percent = format!("{:+.2}", r.recovery_error_percent()),
                        recovery_with_normal_shock =
                            format!("{:.4}", r.theory.recovery_with_normal_shock)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.ramp_inlet_distortion_percent_mass_flow",
                        distortion = format!("{:.2}", 100.0 * r.measured.distortion),
                        mass_flow_ratio =
                            format!("{:.3}", r.measured.mass_flow_ratio.unwrap_or(f64::NAN)),
                        mean_mach = format!("{:.3}", r.measured.mean_mach),
                        mach3 = format!("{:.3}", r.theory.mach3)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_ramp_inlet(case, spec) {
        Ok(()) => {
            let t = spec.theory();
            println!(
                "{}",
                ui_text::tr!(
                    "cli.ramp_inlet_theory_recovery_shock_angles",
                    recovery = format!("{:.4}", t.as_ref().map_or(f64::NAN, |t| t.recovery)),
                    beta1_deg = format!("{:.2}", t.as_ref().map_or(f64::NAN, |t| t.beta1_deg)),
                    beta2_deg = format!("{:.2}", t.as_ref().map_or(f64::NAN, |t| t.beta2_deg)),
                    end_time_s = format!("{:.3e}", spec.end_time_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-10: `orion inlet-analysis` — see `Command::InletAnalysis`.
#[allow(clippy::too_many_arguments)]
pub fn inlet_analysis(
    case: &std::path::Path,
    axis: &str,
    position: f64,
    cut_axis: &str,
    range: &str,
    free: (f64, f64, f64),
    capture_area: Option<f64>,
) -> i32 {
    use post_processing::inlet_analysis::{analyse_plane, FreeStream, Gas, PlaneSpec};
    let axis_index = |s: &str| match s.to_ascii_lowercase().as_str() {
        "x" => Ok(0usize),
        "y" => Ok(1),
        "z" => Ok(2),
        other => Err(ui_text::tr!("cli.the_axis_is_not_x_y", other = other)),
    };
    let run = || -> Result<(), String> {
        let a = axis_index(axis)?;
        let c = axis_index(cut_axis)?;
        let (lo, hi) = range
            .split_once(',')
            .and_then(|(l, h)| Some((l.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?)))
            .ok_or(ui_text::tr!("cli.the_range_must_be_two_numbers"))?;
        let (p, t, mach) = free;
        let gas = Gas::AIR;
        let time = meshing::ramp_inlet::solved_time(case)?;
        let cells = meshing::ramp_inlet::read_cells(case, &time)?;
        let r = analyse_plane(
            &cells.as_data(),
            &PlaneSpec {
                axis: a,
                position,
                cut_axis: c,
                lo,
                hi,
                capture_area_m2: capture_area,
            },
            &FreeStream {
                p_pa: p,
                t_k: t,
                speed_m_s: mach * (gas.gamma * gas.r * t).sqrt(),
            },
            &gas,
        )?;
        println!(
            "{}",
            ui_text::tr!(
                "cli.inlet_analysis_plane_at_m_cells",
                to_ascii_lowercase = axis.to_ascii_lowercase(),
                plane_position = format!("{:.5}", r.plane_position),
                cells = r.cells,
                area_m2 = format!("{:.4e}", r.area_m2)
            )
        );
        println!(
            "{}",
            ui_text::tr!(
                "cli.inlet_analysis_total_pressure_recovery",
                recovery = format!("{:.4}", r.recovery),
                recovery_area_weighted = format!("{:.4}", r.recovery_area_weighted),
                distortion = format!("{:.2}", 100.0 * r.distortion),
                mean_mach = format!("{:.3}", r.mean_mach)
            )
        );
        match r.mass_flow_ratio {
            Some(m) => println!(
                "{}",
                ui_text::tr!(
                    "cli.inlet_analysis_mass_flow_kg_s",
                    mass_flow_kg_s = format!("{:.4e}", r.mass_flow_kg_s),
                    m = format!("{:.4}", m)
                )
            ),
            None => println!(
                "{}",
                ui_text::tr!(
                    "cli.inlet_analysis_mass_flow_kg_s_2",
                    mass_flow_kg_s = format!("{:.4e}", r.mass_flow_kg_s)
                )
            ),
        }
        if r.reverse_cells > 0 {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.warning_cells_of_the_plane_have",
                    reverse_cells = r.reverse_cells
                )
            );
        }
        Ok(())
    };
    match run() {
        Ok(()) => EXIT_SUCCESS,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-25: `orion falling-sphere --spin` — see `Command::FallingSphere`.
pub fn spinning_sphere(
    case: &std::path::Path,
    spec: &meshing::spinning_sphere::SpinSpec,
    report: bool,
) -> i32 {
    use meshing::spinning_sphere::{spin_report, write_spin};
    if report {
        return match spin_report(case, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.falling_sphere_spin_decay_time_s",
                        fitted_tau_s = format!("{:.4e}", r.fitted_tau_s),
                        samples = r.samples,
                        reynolds = format!("{:.4}", r.reynolds),
                        stokes_tau_s = format!("{:.4e}", r.stokes_tau_s),
                        error_percent = format!("{:+.2}", r.error_percent())
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.falling_sphere_spin_fell_to_of",
                        decay_ratio = format!("{:.4}", r.decay_ratio),
                        stokes_decay_ratio = format!("{:.4}", r.stokes_decay_ratio),
                        max_drift_m_s = format!("{:.2e}", r.max_drift_m_s)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_spin(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.falling_sphere_spin_rad_s_decaying",
                    omega0_rad_s = format!("{:.2}", spec.omega0_rad_s()),
                    decay_time_s = format!("{:.3e}", spec.decay_time_s()),
                    reynolds = format!("{:.4}", spec.reynolds()),
                    end_time_s = format!("{:.3e}", spec.end_time_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-25: `orion falling-sphere` — see `Command::FallingSphere`.
pub fn falling_sphere(
    case: &std::path::Path,
    spec: &meshing::falling_sphere::SphereSpec,
    report: bool,
    prescribed_speed: Option<f64>,
) -> i32 {
    use meshing::falling_sphere::{case_report, prescribed_report, write_prescribed, write_sphere};
    if let Some(speed) = prescribed_speed {
        if report {
            return match prescribed_report(case, spec, speed) {
                Ok(r) => {
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.falling_sphere_prescribed_m_s_reynolds",
                            speed = format!("{:.5}", speed),
                            reynolds = format!("{:.3}", r.reynolds),
                            drag_n = format!("{:.4e}", r.drag_n),
                            cd = format!("{:.3}", r.cd),
                            drift = format!("{:.2}", 100.0 * r.drift)
                        )
                    );
                    println!(
                        "{}",
                        ui_text::tr!(
                            "cli.falling_sphere_cd_against_schiller",
                            cd_schiller_naumann = format!("{:.3}", r.cd_schiller_naumann),
                            error_percent = format!("{:+.2}", r.error_percent()),
                            cd_oseen = format!("{:.3}", r.cd_oseen),
                            oseen_error_percent = format!("{:+.2}", r.oseen_error_percent())
                        )
                    );
                    if let Some(e) = r.path_error_m {
                        println!(
                            "{}",
                            ui_text::tr!(
                                "cli.falling_sphere_the_mesh_moved_m",
                                e = format!("{:+.3e}", e),
                                diameter_m = format!("{:.2e}", e / spec.diameter_m)
                            )
                        );
                    }
                    EXIT_SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", ui_text::tr!("cli.error", e = e));
                    EXIT_OPERATIONAL_FAILURE
                }
            };
        }
        return match write_prescribed(case, spec, speed) {
            Ok(()) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.falling_sphere_prescribed_speed_m_s",
                        speed = format!("{:.5}", speed),
                        speed2 = format!("{:.3}", spec.reynolds(speed)),
                        cd_schiller_naumann = format!(
                            "{:.5}",
                            spec.terminal_speed(meshing::falling_sphere::cd_schiller_naumann)
                        )
                    )
                );
                EXIT_SUCCESS
            }
            Err(problems) => {
                for p in problems {
                    eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
                }
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if report {
        return match case_report(case, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.falling_sphere_terminal_speed_m_s",
                        terminal_m_s = format!("{:.5}", r.terminal_m_s),
                        reynolds = format!("{:.3}", r.reynolds),
                        fallen_diameters = format!("{:.1}", r.fallen_diameters),
                        residual_acceleration = format!("{:.2}", 100.0 * r.residual_acceleration)
                    )
                );
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.falling_sphere_drag_balance_m_s",
                        schiller_naumann_m_s = format!("{:.5}", r.schiller_naumann_m_s),
                        error_percent = format!("{:+.2}", r.error_percent()),
                        oseen_m_s = format!("{:.5}", r.oseen_m_s),
                        oseen_error_percent = format!("{:+.2}", r.oseen_error_percent())
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_sphere(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.falling_sphere_drag_balance_speed_m",
                    cd_schiller_naumann = format!(
                        "{:.5}",
                        spec.terminal_speed(meshing::falling_sphere::cd_schiller_naumann)
                    ),
                    relaxation_time_s = format!("{:.2e}", spec.relaxation_time_s()),
                    end_time_s = format!("{:.2e}", spec.end_time_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-11: `orion nozzle-case` — see `Command::NozzleCase`.
pub fn nozzle_case(
    case: &std::path::Path,
    spec: &meshing::nozzle_thrust::NozzleSpec,
    report: bool,
) -> i32 {
    use meshing::nozzle_thrust::{exit_result, write_nozzle};
    let iso = spec.isentropic();
    if report {
        let Some(time) = latest_time_folder(case) else {
            eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_solved"));
            return EXIT_OPERATIONAL_FAILURE;
        };
        return match exit_result(case, &time, spec) {
            Ok(r) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.nozzle_case_thrust_n_per_metre",
                        thrust_n_m = format!("{:.2}", r.thrust_n_m),
                        thrust_n_m2 = format!("{:.2}", iso.thrust_n_m),
                        thrust_n_m3 =
                            format!("{:+.2}", (r.thrust_n_m / iso.thrust_n_m - 1.0) * 100.0),
                        mass_flow_kg_s_m = format!("{:.4}", r.mass_flow_kg_s_m),
                        mass_flow_kg_s_m2 = format!("{:.4}", iso.mass_flow_kg_s_m),
                        mass_flow_kg_s_m3 = format!(
                            "{:+.2}",
                            (r.mass_flow_kg_s_m / iso.mass_flow_kg_s_m - 1.0) * 100.0
                        ),
                        exit_pressure_pa = format!("{:.0}", r.exit_pressure_pa),
                        exit_pressure_pa2 = format!("{:.0}", iso.exit_pressure_pa)
                    )
                );
                EXIT_SUCCESS
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error", e = e));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    match write_nozzle(case, spec) {
        Ok(()) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.nozzle_case_exit_mach_isentropic_thrust",
                    exit_mach = format!("{:.3}", iso.exit_mach),
                    thrust_n_m = format!("{:.2}", iso.thrust_n_m),
                    mass_flow_kg_s_m = format!("{:.4}", iso.mass_flow_kg_s_m),
                    end_time_s = format!("{:.4e}", spec.end_time_s())
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// ADV-40: `orion venturi-case` — see `Command::VenturiCase`.
pub fn venturi_case(case: &std::path::Path, spec: &case_writer::venturi::VenturiSpec) -> i32 {
    match case_writer::venturi::write_venturi_case(case, spec) {
        Ok(s) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.venturi_case_throat_velocity_m_s",
                    throat_velocity_m_s = format!("{:.3}", s.throat_velocity_m_s),
                    ideal_throat_pressure_pa = format!("{:.0}", s.ideal_throat_pressure_pa),
                    cavitation_number = format!("{:.3}", s.cavitation_number),
                    tr = if s.expects_vapour {
                        ui_text::tr!("cli.vapour_expected")
                    } else {
                        ui_text::tr!("cli.no_vapour_expected")
                    },
                    cells = s.cells,
                    end_time_s = format!("{:.3}", s.end_time_s)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-06: `orion time-step-study` — see `Command::TimeStepStudy`.
#[allow(clippy::too_many_arguments)]
pub fn time_step_study(
    case: &std::path::Path,
    dt: f64,
    ratio: f64,
    probe_field: Option<&str>,
    probe: usize,
    component: Option<&str>,
    coefficient: Option<&str>,
    openfoam: Option<&str>,
) -> i32 {
    use numerical_trust::study::OutputQuantity;
    use numerical_trust::time_step_study::{
        next_study_folder, prepare_time_step_study, run_time_step_study, time_step_result,
        TimeStepQuantity,
    };
    let quantity = match (
        probe_field,
        coefficient.map(str::to_ascii_lowercase).as_deref(),
    ) {
        (Some(field), None) => {
            let component = match component.map(str::to_ascii_lowercase).as_deref() {
                None => None,
                Some("x") => Some(0),
                Some("y") => Some(1),
                Some("z") => Some(2),
                Some(other) => {
                    eprintln!(
                        "{}",
                        ui_text::tr!("cli.error_unknown_component_use_component_x", other = other)
                    );
                    return EXIT_INVALID_INVOCATION;
                }
            };
            TimeStepQuantity::Probe {
                field: field.to_string(),
                index: probe,
                component,
            }
        }
        (None, Some("cd")) => TimeStepQuantity::Coefficient(OutputQuantity::Cd),
        (None, Some("cl")) => TimeStepQuantity::Coefficient(OutputQuantity::Cl),
        (None, Some("cm")) => TimeStepQuantity::Coefficient(OutputQuantity::Cm),
        (None, Some(other)) => {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_unknown_coefficient_use_coefficient",
                    other = other
                )
            );
            return EXIT_INVALID_INVOCATION;
        }
        _ => {
            eprintln!("{}", ui_text::tr!("cli.error_no_quantity_was_chosen_pass"));
            return EXIT_INVALID_INVOCATION;
        }
    };
    let folder = next_study_folder(case);
    let study = match prepare_time_step_study(case, &folder, dt, ratio) {
        Ok(study) => study,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_INVALID_INVOCATION;
        }
    };
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    eprintln!(
        "{}",
        ui_text::tr!(
            "cli.time_step_study_time_steps_s",
            time_steps = study.time_steps[0],
            time_steps2 = study.time_steps[1],
            time_steps3 = study.time_steps[2],
            end_time = study.end_time
        )
    );
    let bridge_installation = installation.clone();
    let make_backend = move || -> Box<dyn wsl2_bridge::Backend + Send> {
        Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
            &bridge_installation,
        ))
    };
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    if let Err(why) = run_time_step_study(&study, &installation, 1, &make_backend, &cancelled) {
        eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
        return EXIT_OPERATIONAL_FAILURE;
    }
    match time_step_result(&study, &quantity) {
        Ok(result) => {
            for line in result.lines() {
                println!("{line}");
            }
            0
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-13: `orion validate` — see `Command::Validate`.
pub fn validate(
    case_id: Option<&str>,
    all: bool,
    list: bool,
    into: Option<&std::path::Path>,
    openfoam: Option<&str>,
) -> i32 {
    use crate::validation as v;
    let library = match v::library() {
        Ok(library) => library,
        Err(why) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_reinstall_orion_or_report_this", why = why)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let selection = match case_id {
        _ if list => v::Selection::List,
        _ if all => v::Selection::All,
        Some(id) => v::Selection::One(id),
        None => {
            eprintln!("{}", ui_text::tr!("cli.error_no_case_was_chosen_pass"));
            return EXIT_INVALID_INVOCATION;
        }
    };
    let chosen = match v::select(&library, &selection) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_INVALID_INVOCATION;
        }
    };
    if list {
        // not-ui-text: machine-read stdout line
        println!("case\tname\tpublished\ttolerance\tquantity\tsource\tcitation");
        for c in &chosen {
            let unit = match c.tolerance_unit {
                v::ToleranceUnit::Percent => "%",
                // not-ui-text: machine-read stdout line
                v::ToleranceUnit::Degree => " deg",
            };
            println!(
                "{}\t{}\t{}\t{}{unit}\t{}\t{}\t{}",
                c.id, c.name, c.published, c.tolerance, c.quantity, c.source, c.citation
            );
        }
        return EXIT_SUCCESS;
    }
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    if !v::supports(&installation) {
        eprintln!("{}", ui_text::tr!("cli.error_the_validation_library_needs"));
        return EXIT_OPERATIONAL_FAILURE;
    }
    let bridge_installation = installation.clone();
    let make_backend = move || -> Box<dyn wsl2_bridge::Backend + Send> {
        Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
            &bridge_installation,
        ))
    };
    let folder = match into {
        Some(folder) => folder.to_path_buf(),
        None => v::next_run_folder(std::path::Path::new(".")),
    };
    let folder = match std::path::absolute(&folder) {
        Ok(folder) => folder,
        Err(e) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_the_folder_cannot_be_used", e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if v::run_library(&chosen, &folder, &installation, &make_backend) == 0 {
        EXIT_SUCCESS
    } else {
        EXIT_OPERATIONAL_FAILURE
    }
}

/// NUM-08 / NUM-10: `orion compare-study` — see `Command::CompareStudy`.
pub fn compare_study(
    case: &std::path::Path,
    setup: &std::path::Path,
    vary: &str,
    length_unit: &str,
    parallel: usize,
    openfoam: Option<&str>,
) -> i32 {
    use crate::compare_study as cs;
    let Some(kind) = cs::CompareKind::parse(vary) else {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_unknown_setting_use_vary_schemes", vary = vary)
        );
        return EXIT_INVALID_INVOCATION;
    };
    let unit = match length_unit.to_ascii_lowercase().as_str() {
        "mm" => case_writer::units::LengthUnit::Millimetre,
        "cm" => case_writer::units::LengthUnit::Centimetre,
        "m" => case_writer::units::LengthUnit::Metre,
        "in" => case_writer::units::LengthUnit::Inch,
        "ft" => case_writer::units::LengthUnit::Foot,
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_length_unit_use_length", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let state = match std::fs::read_to_string(setup)
        .map_err(|e| ui_text::tr!("cli.it_could_not_be_read", e = e))
        .and_then(|t| crate::setup_file::from_text(&t))
    {
        Ok(state) => state,
        Err(why) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_the_setup_file_cannot_be", why = why)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    let study_dir = cs::next_study_folder(case, kind);
    let made = match cs::prepare(case, &state, Some(unit), kind, &study_dir) {
        Ok(made) => made,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    eprintln!(
        "{}",
        ui_text::tr!("cli.cases_solving", title = kind.title(), made = made.len())
    );
    let timeout = std::time::Duration::from_secs(6 * 3600);
    if let Err(why) = cs::run(&made, &installation, parallel, timeout) {
        eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
        return EXIT_OPERATIONAL_FAILURE;
    }
    match cs::write_outputs(&study_dir, kind) {
        Ok((_, table)) => {
            print!("{table}");
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.wrote_and_in_the_study_folder",
                    cs = cs::TABLE_FILE,
                    cs2 = cs::PLOT_FILE
                )
            );
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-18: `orion symmetry-check` — see `Command::SymmetryCheck`.
pub fn symmetry_check(
    case: &std::path::Path,
    normal: &str,
    point: Option<&str>,
    tolerance: f64,
    patches: &[String],
    density: f64,
) -> i32 {
    use post_processing::symmetry_check::{check_case, SymmetryPlane};
    let invalid = |why: String| {
        eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
        EXIT_INVALID_INVOCATION
    };
    let normal = match parse_force_direction(normal) {
        Ok(n) => n,
        Err(why) => return invalid(why.replace("force direction", "normal")),
    };
    let point = match point {
        None => [0.0; 3],
        Some(text) => {
            let parts: Result<Vec<f64>, _> =
                text.split(',').map(|t| t.trim().parse::<f64>()).collect();
            match parts.ok().as_deref() {
                Some(&[x, y, z]) => [x, y, z],
                _ => {
                    return invalid(ui_text::tr!(
                        "cli.the_point_is_not_three_numbers",
                        text = text
                    ))
                }
            }
        }
    };
    if !density.is_finite() || density <= 0.0 {
        return invalid(ui_text::tr!("cli.density_must_be_above_0_kg").to_string());
    }
    let plane = match SymmetryPlane::new(point, normal) {
        Ok(p) => p,
        Err(why) => return invalid(why),
    };
    match check_case(case, patches, density, plane, tolerance) {
        Ok(check) => {
            print!("{}", check.report());
            if check.symmetric {
                EXIT_SUCCESS
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-18: `orion periodicity-check` — see `Command::PeriodicityCheck`.
pub fn periodicity_check(case: &std::path::Path, tolerance: f64, density: f64) -> i32 {
    if !density.is_finite() || density <= 0.0 {
        eprintln!("{}", ui_text::tr!("cli.error_density_must_be_above_0"));
        return EXIT_INVALID_INVOCATION;
    }
    if !tolerance.is_finite() || tolerance < 0.0 {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_tolerance_must_be_a_percentage")
        );
        return EXIT_INVALID_INVOCATION;
    }
    match post_processing::periodicity_check::check_case(case, density, tolerance) {
        Ok(check) => {
            print!("{}", check.report());
            if check.periodic {
                EXIT_SUCCESS
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-16: `orion run-container` — see `Command::RunContainer`.
pub fn run_container(case: &std::path::Path, image: &str, engine: &str) -> i32 {
    if let Some(problem) = run_control::container::image_problem(image) {
        eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
        return EXIT_INVALID_INVOCATION;
    }
    let result = run_control::container::run(engine, image, case, |step| {
        eprintln!(
            "{}",
            ui_text::tr!("cli.running_in_the_container", step = step.name)
        );
    });
    match result {
        Ok(done) => {
            for d in &done {
                // not-ui-text: machine-read stdout line
                println!("step {} {:.1}s", d.name, d.seconds);
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_6", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-04: `orion record-actions` — see `Command::RecordActions`.
pub fn record_actions(project_dir: &std::path::Path, name: &str, out: &std::path::Path) -> i32 {
    if out.exists() {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_the_output_file_already_exists")
        );
        return EXIT_INVALID_INVOCATION;
    }
    let (script, objects) = match crate::action_script::record(project_dir, name) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Err(why) = crate::action_script::save(&script, &objects, out) {
        eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!(
        "{}",
        ui_text::tr!(
            "cli.recorded_action_s_of_project",
            actions = script.actions.len(),
            name = name
        )
    );
    EXIT_SUCCESS
}

/// INT-04: `orion replay-actions` — see `Command::ReplayActions`.
pub fn replay_actions(
    script: &std::path::Path,
    project_dir: &std::path::Path,
    name: &str,
    write_case: Option<&std::path::Path>,
) -> i32 {
    let loaded = match crate::action_script::load(script) {
        Ok(s) => s,
        Err(why) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_record_the_session_again_with", why = why)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    if project_store::project_file::project_exists(project_dir, name) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_a_project_named_already_exists", name = name)
        );
        return EXIT_INVALID_INVOCATION;
    }
    let objects = crate::action_script::objects_folder(script);
    let replayed = match crate::action_script::replay(&loaded, &objects, project_dir, name) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Some(case) = write_case {
        if let Err(why) = crate::action_script::write_case_files(&replayed.state, case) {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_case_setup_s_files_could", why = why, name = name)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    println!(
        "{}",
        ui_text::tr!(
            "cli.replayed_action_s_into_project",
            actions = replayed.actions,
            name = name
        )
    );
    EXIT_SUCCESS
}

/// INT-09: `orion export-mesh` — see `Command::ExportMesh`.
pub fn export_mesh(
    case: &std::path::Path,
    format: &str,
    out: &std::path::Path,
    results: Option<&str>,
) -> i32 {
    let vtk = format.eq_ignore_ascii_case("vtk");
    let cgns = format.eq_ignore_ascii_case("cgns");
    if !vtk && !cgns && !format.eq_ignore_ascii_case("gmsh") {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_is_not_a_format_orion", format = format)
        );
        return EXIT_INVALID_INVOCATION;
    }
    if out.exists() {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_the_output_already_exists_choose")
        );
        return EXIT_INVALID_INVOCATION;
    }
    if cgns {
        let fields = match results {
            None => None,
            Some(time) => {
                let time = if time.is_empty() {
                    latest_time_folder(case)
                } else {
                    Some(time.to_string())
                };
                let loaded = time.and_then(|t| {
                    post_processing::field_reader::read_result_fields(&case.join(t)).ok()
                });
                match loaded {
                    Some(f) => Some(f),
                    None => {
                        eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_readable"));
                        return EXIT_OPERATIONAL_FAILURE;
                    }
                }
            }
        };
        return match meshing::cgns::export_cgns(case, fields.as_ref(), out) {
            Ok(summary) => {
                print_mesh_summary(&summary);
                EXIT_SUCCESS
            }
            Err(why) => {
                eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    if vtk {
        return match meshing::vtk_exchange::export_vtk_folder(case, out) {
            Ok(summary) => {
                print_mesh_summary(&summary);
                EXIT_SUCCESS
            }
            Err(why) => {
                eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
                EXIT_OPERATIONAL_FAILURE
            }
        };
    }
    let text = match meshing::mesh_formats::gmsh_text(case) {
        Ok(t) => t,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let summary = match meshing::mesh_formats::MeshSummary::of_case(case) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    if let Err(e) = std::fs::write(out, text) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_the_file_could_not_be", kind = e.kind())
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    print_mesh_summary(&summary);
    EXIT_SUCCESS
}

fn print_mesh_summary(summary: &meshing::mesh_formats::MeshSummary) {
    // not-ui-text: machine-read stdout line
    println!("cells {}", summary.cells);
    for (name, faces) in &summary.patches {
        // not-ui-text: machine-read stdout line
        println!("patch {name} {faces}");
    }
}

/// PRJ-06: `orion import-case` — see `Command::ImportCase`.
pub fn import_case(case: &std::path::Path, into: &std::path::Path, name: Option<&str>) -> i32 {
    let name = match name {
        Some(name) => name.to_string(),
        None => crate::case_import::free_name(into, &crate::case_import::default_name(case)),
    };
    match crate::case_import::import_case(case, into, &name, Default::default()) {
        Ok(report) => {
            // not-ui-text: machine-read stdout line
            println!("project {}", report.project_name);
            for line in report.lines() {
                println!("{line}");
            }
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-09: `orion import-mesh` — see `Command::ImportMesh`.
pub fn import_mesh(case: &std::path::Path, format: &str, from: &std::path::Path) -> i32 {
    let cgns = format.eq_ignore_ascii_case("cgns");
    if !cgns && !format.eq_ignore_ascii_case("vtk") {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_is_not_a_format_orion_2", format = format)
        );
        return EXIT_INVALID_INVOCATION;
    }
    if case.join("constant/polyMesh/points").exists() {
        eprintln!("{}", ui_text::tr!("cli.error_the_case_already_has_a"));
        return EXIT_INVALID_INVOCATION;
    }
    let imported = if cgns {
        meshing::cgns::import_cgns(from, case)
    } else {
        meshing::vtk_exchange::import_vtk(from, case)
    };
    match imported {
        Ok(summary) => {
            print_mesh_summary(&summary);
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// RUN-06: `orion decomposition-preview` — see `Command::DecompositionPreview`.
pub fn decomposition_preview(
    case: &std::path::Path,
    cores: u32,
    method: &str,
    openfoam: Option<&str>,
) -> i32 {
    use case_writer::dict_writer::DecompositionMethod;
    let Some(method) = DecompositionMethod::from_keyword(&method.to_ascii_lowercase()) else {
        eprintln!(
            "{}",
            ui_text::tr!(
                "cli.error_unknown_method_use_method_scotch",
                method = method
            )
        );
        return EXIT_INVALID_INVOCATION;
    };
    if cores < 2 {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_cores_is_too_few_give", cores = cores)
        );
        return EXIT_INVALID_INVOCATION;
    }
    let saved: SavedState = crate::state_file::StateFile::in_app_data()
        .and_then(|f| f.load())
        .unwrap_or_default();
    let installation = match resolve_installation(
        openfoam,
        &saved.openfoam,
        &wsl2_bridge::installation::WslProbe,
    ) {
        Ok(installation) => installation,
        Err(refusal) => {
            eprintln!("{}", refusal.message);
            return refusal.exit_code;
        }
    };
    let mut bridge = wsl2_bridge::Wsl2Bridge::for_installation(&installation);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    match run_control::decomposition_preview::preview(
        &mut bridge,
        &installation.distribution,
        case,
        &std::env::temp_dir(),
        cores,
        method,
        &cancel,
    ) {
        Ok(p) => {
            for line in p.stats.report_lines() {
                println!("{line}");
            }
            if let Some(i) = p.independent_imbalance_percent {
                eprintln!(
                    "{}",
                    ui_text::tr!(
                        "cli.independent_count_from_celldecomposition",
                        i = format!("{:.4}", i)
                    )
                );
            }
            if let Some(r) = p.reported_imbalance_percent {
                eprintln!(
                    "{}",
                    ui_text::tr!("cli.decomposepar_reports", r = format!("{:.4}", r))
                );
            }
            EXIT_SUCCESS
        }
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_5", why = why));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// MSH-20: `orion shock-check` — see `Command::ShockCheck`.
pub fn shock_check(case: &std::path::Path, mach: f64, nose_radius: f64, body: &str) -> i32 {
    use meshing::shock_zone::{check_case, standoff_distance, BluntBody};
    let body = match body.to_ascii_lowercase().as_str() {
        "cylinder" => BluntBody::Cylinder,
        "sphere" => BluntBody::Sphere,
        other => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_unknown_body_use_body_cylinder", other = other)
            );
            return EXIT_INVALID_INVOCATION;
        }
    };
    match check_case(case, body, mach, nose_radius) {
        Ok(zone) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.shock_check_standoff_m_recommended_size",
                    label = body.label(),
                    nose_radius = format!("{:.5}", standoff_distance(body, mach, nose_radius)),
                    recommended = format!("{:.5}", zone.recommended),
                    faces = zone.faces,
                    cells = zone.cells.len(),
                    largest_spacing = format!("{:.5}", zone.largest_spacing)
                )
            );
            match zone.warning() {
                Some(w) => println!("{}", ui_text::tr!("cli.warning_3", w = w)),
                None if zone.faces == 0 => println!("{}", ui_text::tr!("cli.no_shock_found_in_p")),
                None => println!("{}", ui_text::tr!("cli.shock_zone_ok")),
            }
            EXIT_SUCCESS
        }
        Err(problem) => {
            eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-20: `orion check-references` — see `Command::CheckReferences`.
pub fn check_references(phase: Option<&str>) -> i32 {
    use numerical_trust::reference_definitions as defs;
    if let Some(p) = phase {
        if !defs::is_known_phase(p) {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_unknown_phase_use_phase_with",
                    p = p,
                    defs = defs::PHASES.join(", ")
                )
            );
            return EXIT_INVALID_INVOCATION;
        }
    }
    let cases = match defs::embedded() {
        Ok(c) => c,
        Err(problem) => {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_reinstall_orion_or_report_this_2",
                    problem = problem
                )
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let report = defs::check_phase(&cases, phase);
    for check in &report.cases {
        let Some(def) = cases.iter().find(|c| c.id == check.id) else {
            continue;
        };
        println!(
            "{}\t{}/5\t{}\t{}\t{} {}",
            def.id,
            check.filled(),
            def.open_data_source,
            def.quantity,
            def.tolerance.map(|t| t.to_string()).unwrap_or_default(),
            def.tolerance_unit
        );
        if !check.missing.is_empty() {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_reference_case_has_no_fill",
                    id = check.id,
                    missing = check.missing.join(", ")
                )
            );
        }
    }
    println!(
        "{}",
        ui_text::tr!(
            "cli.check_references_cases_percent_of_fields",
            cases = report.cases.len(),
            percent_filled = format!("{:.0}", report.percent_filled())
        )
    );
    if report.is_complete() {
        EXIT_SUCCESS
    } else {
        EXIT_OPERATIONAL_FAILURE
    }
}

// PHY-08 / PHY-06: the inputs of `orion forward-step-case`.
#[derive(clap::Args, Debug, Clone)]
pub struct ForwardStepArgs {
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_case_help"))]
    pub case: std::path::PathBuf,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_mach_help"))]
    #[arg(long, default_value_t = 3.0)]
    pub mach: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_pressure_help"))]
    #[arg(long, value_name = "PA", default_value_t = 100000.0)]
    pub pressure: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_temperature_help"))]
    #[arg(long, value_name = "K", default_value_t = 300.0)]
    pub temperature: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_step_height_help"))]
    #[arg(long, value_name = "M", default_value_t = 0.2)]
    pub step_height: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_cells_per_step_help"))]
    #[arg(long, value_name = "N", default_value_t = 16)]
    pub cells_per_step: usize,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_flux_help"))]
    #[arg(long, default_value = "kurganov")]
    pub flux: String,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_limiter_help"))]
    #[arg(long, default_value = "van-leer")]
    pub limiter: String,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_gas_help"))]
    #[arg(long, value_name = "MODEL")]
    pub gas: Option<String>,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_mol_weight_help"))]
    #[arg(long, value_name = "KG_KMOL", default_value_t = 28.965_86)]
    pub mol_weight: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_cp_help"))]
    #[arg(long, value_name = "J_KG_K", default_value_t = 1005.0)]
    pub cp: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_mu_help"))]
    #[arg(long, value_name = "PA_S")]
    pub mu: Option<f64>,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_sutherland_as_help"))]
    #[arg(long, default_value_t = 1.458e-6)]
    pub sutherland_as: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_sutherland_ts_help"))]
    #[arg(long, value_name = "K", default_value_t = 110.4)]
    pub sutherland_ts: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_prandtl_help"))]
    #[arg(long, default_value_t = 0.72)]
    pub prandtl: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_outlet_help"))]
    #[arg(long, default_value = "auto")]
    pub outlet: String,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_end_time_help"))]
    #[arg(long, value_name = "S")]
    pub end_time: Option<f64>,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_max_co_help"))]
    #[arg(long, default_value_t = 0.2)]
    pub max_co: f64,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_delta_t_help"))]
    #[arg(long, value_name = "S")]
    pub delta_t: Option<f64>,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_write_interval_help"))]
    #[arg(long, value_name = "S")]
    pub write_interval: Option<f64>,
    #[arg(help = ui_text::tr!("cli_args.forward_step_args_time_scheme_help"))]
    #[arg(long, default_value = "euler")]
    pub time_scheme: String,
}

/// The case `ForwardStepArgs` describe, or the message for an unknown name.
pub fn forward_step_spec(
    args: &ForwardStepArgs,
) -> Result<case_writer::compressible::ForwardStepSpec, String> {
    use case_writer::compressible::*;
    let flux = match args.flux.to_ascii_lowercase().as_str() {
        "kurganov" => FluxScheme::Kurganov,
        "tadmor" => FluxScheme::Tadmor,
        other => {
            return Err(ui_text::tr!(
                "cli.error_unknown_flux_scheme_use_flux",
                other = other
            ))
        }
    };
    let limiter = match args.limiter.to_ascii_lowercase().as_str() {
        "van-leer" | "vanleer" => Limiter::VanLeer,
        "van-albada" | "vanalbada" => Limiter::VanAlbada,
        "minmod" => Limiter::Minmod,
        other => {
            return Err(ui_text::tr!(
                "cli.error_unknown_limiter_use_limiter_van",
                other = other
            ))
        }
    };
    let scheme = match args.time_scheme.to_ascii_lowercase().as_str() {
        "euler" => TimeScheme::Euler,
        "backward" => TimeScheme::Backward,
        other => {
            return Err(ui_text::tr!(
                "cli.error_unknown_time_scheme_use_time",
                other = other
            ))
        }
    };
    let gas = match args.gas.as_deref() {
        Some("air-sutherland") => GasModel::air_sutherland(),
        Some("air-sutherland-fitted") => GasModel::air_sutherland_fitted(),
        Some("air-constant") => GasModel::air_constant(),
        Some(other) => {
            return Err(ui_text::tr!(
                "cli.error_unknown_gas_model_use_air_2",
                other = other
            ))
        }
        None => GasModel::perfect_gas(
            ui_text::tr!("cli.user_gas"),
            args.mol_weight,
            args.cp,
            match args.mu {
                Some(mu_pa_s) => TransportLaw::Constant {
                    mu_pa_s,
                    prandtl: args.prandtl,
                },
                None => TransportLaw::Sutherland {
                    a_s: args.sutherland_as,
                    t_s_k: args.sutherland_ts,
                },
            },
        ),
    };
    let mut spec = ForwardStepSpec {
        step_height_m: args.step_height,
        cells_per_step_height: args.cells_per_step,
        mach: args.mach,
        pressure_pa: args.pressure,
        temperature_k: args.temperature,
        gas,
        outlet: OutletKind::Supersonic,
        flux,
        limiter,
        time: TimeControls {
            end_time_s: 0.0,
            adjustable: args.delta_t.is_none(),
            max_courant: args.max_co,
            delta_t_s: args.delta_t.unwrap_or(0.0),
            write_interval_s: 0.0,
            scheme,
        },
    };
    spec.time.end_time_s = args.end_time.unwrap_or_else(|| spec.default_end_time_s());
    spec.time.write_interval_s = args.write_interval.unwrap_or(spec.time.end_time_s / 10.0);
    spec.outlet = match args.outlet.to_ascii_lowercase().as_str() {
        "auto" if spec.mach >= 1.0 => OutletKind::Supersonic,
        "auto" | "non-reflecting" => spec.non_reflecting_outlet(),
        "supersonic" => OutletKind::Supersonic,
        "fixed-pressure" => OutletKind::FixedPressure {
            pressure_pa: spec.pressure_pa,
        },
        other => {
            return Err(ui_text::tr!(
                "cli.error_unknown_outlet_use_outlet_auto",
                other = other
            ))
        }
    };
    Ok(spec)
}

/// PHY-08 / PHY-06: `orion forward-step-case` — see `Command::ForwardStepCase`.
pub fn forward_step_case(args: &ForwardStepArgs) -> i32 {
    let spec = match forward_step_spec(args) {
        Ok(spec) => spec,
        Err(message) => {
            eprintln!("{message}");
            return EXIT_INVALID_INVOCATION;
        }
    };
    match case_writer::compressible::write_forward_step_case(&args.case, &spec) {
        Ok(s) => {
            println!(
                "{}",
                ui_text::tr!(
                    "cli.forward_step_case_u_m_s",
                    velocity_m_s = format!("{:.2}", s.velocity_m_s),
                    density_kg_m3 = format!("{:.4}", s.density_kg_m3),
                    gamma = format!("{:.4}", s.gamma),
                    cells = s.cells,
                    first_time_step_s = format!("{:.3e}", s.first_time_step_s),
                    end_time_s = format!("{:.4e}", s.end_time_s)
                )
            );
            EXIT_SUCCESS
        }
        Err(problems) => {
            for p in problems {
                eprintln!("{}", ui_text::tr!("cli.error_3", p = p));
            }
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

fn write_text(path: &std::path::Path, text: &str) -> Result<(), i32> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    project_store::atomic_write::atomic_write(path, text.as_bytes()).map_err(|e| {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_choose_a", name = name, e = e)
        );
        EXIT_OPERATIONAL_FAILURE
    })
}

/// NUM-11: `orion lhs-design` — see `Command::LhsDesign`.
pub fn lhs_design(vars: &[String], samples: usize, seed: u64, out: &std::path::Path) -> i32 {
    let variables: Result<Vec<_>, String> = vars
        .iter()
        .map(|v| crate::study_design::parse_variable(v))
        .collect();
    let csv = variables.and_then(|v| crate::study_design::design_csv(&v, samples, seed));
    match csv {
        Ok(csv) => match write_text(out, &csv) {
            Ok(()) => {
                println!(
                    "{}",
                    ui_text::tr!(
                        "cli.wrote_a_latin_hypercube_design_of",
                        samples = samples,
                        vars = vars.len(),
                        else_value = if vars.len() == 1 { "" } else { "s" },
                        seed = seed
                    )
                );
                EXIT_SUCCESS
            }
            Err(code) => code,
        },
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// NUM-11: `orion propagate-uncertainty` — see `Command::PropagateUncertainty`.
pub fn propagate_uncertainty(study: &std::path::Path, coefficient: &str) -> i32 {
    let text = crate::study_results::read_study(study)
        .and_then(|r| crate::study_design::propagation_text(&r, coefficient));
    match text {
        Ok(t) => {
            println!("{t}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-12: `orion optimize` — see `Command::Optimize`.
#[allow(clippy::too_many_arguments)]
pub fn optimize(
    vars: &[String],
    evaluator: &str,
    evaluator_args: &[String],
    evals: usize,
    tolerance: f64,
    tool: Option<&str>,
    tool_args: &[String],
    out: Option<&std::path::Path>,
) -> i32 {
    let request = crate::study_design::SearchRequest {
        vars,
        evaluator,
        evaluator_args,
        evals,
        tolerance,
        tool,
        tool_args,
    };
    let never = std::sync::atomic::AtomicBool::new(false);
    let found = crate::study_design::search(&request, &never, &mut |count, result| match result {
        Ok(v) => eprintln!(
            "{}",
            ui_text::tr!(
                "cli.evaluation_of_objective",
                count = count,
                evals = evals,
                v = v
            )
        ),
        Err(e) => eprintln!(
            "{}",
            ui_text::tr!(
                "cli.evaluation_of_failed",
                count = count,
                evals = evals,
                e = e
            )
        ),
    });
    match found {
        Ok(f) => {
            let csv = f.csv();
            print!("{csv}");
            if let Some(path) = out {
                if let Err(code) = write_text(path, &csv) {
                    return code;
                }
            }
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// INT-14: `orion surrogate` — see `Command::Surrogate`.
pub fn surrogate(
    study: &std::path::Path,
    coefficient: &str,
    params: &[String],
    at: Option<&str>,
    table: Option<&std::path::Path>,
) -> i32 {
    let run = || -> Result<(String, String), String> {
        let results = crate::study_results::read_study(study)?;
        let s = crate::study_design::fit_surrogate(&results, coefficient, params)?;
        let at = at.map(crate::study_design::parse_point).transpose()?;
        let text = crate::study_design::surrogate_text(&s, coefficient, at.as_ref())?;
        Ok((text, s.table_csv()))
    };
    match run() {
        Ok((text, csv)) => {
            if let Some(path) = table {
                if let Err(code) = write_text(path, &csv) {
                    return code;
                }
            }
            println!("{text}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-10: `orion note` — see `Command::Note`.
pub fn note(
    dir: &std::path::Path,
    name: &str,
    on: &str,
    text: Option<&str>,
    add_tags: &[String],
    remove_tags: &[String],
) -> i32 {
    use project_store::annotations::{Annotations, Target};
    let run = || -> Result<String, String> {
        if !project_store::project_file::project_exists(dir, name) {
            return Err(ui_text::tr!("cli.there_is_no_project_in_that", name = name));
        }
        let target = match on.split_once(':') {
            None if on == "project" => Target::Project,
            Some(("case", id)) if !id.is_empty() => Target::Case(id.to_string()),
            Some(("run", id)) if !id.is_empty() => Target::Run(id.to_string()),
            _ => return Err(ui_text::tr!("cli.is_not_something_a_note_can", on = on)),
        };
        let mut notes = Annotations::load(dir, name)
            .map_err(|e| ui_text::tr!("cli.the_project_s_notes_could_not", e = e))?;
        let changing = text.is_some() || !add_tags.is_empty() || !remove_tags.is_empty();
        if let Some(t) = text {
            notes.set_text(&target, t)?;
        }
        for tag in add_tags {
            notes.add_tag(&target, tag)?;
        }
        for tag in remove_tags {
            if !notes.remove_tag(&target, tag) {
                return Err(ui_text::tr!(
                    "cli.has_no_tag_check_the_spelling",
                    on = on,
                    tag = tag
                ));
            }
        }
        if changing {
            notes
                .save(dir, name)
                .map_err(|e| ui_text::tr!("cli.the_notes_could_not_be_written", e = e))?;
        }
        let note = notes.note(&target);
        Ok(ui_text::tr!(
            "cli.tags_note",
            on = on,
            tags = note.tags.join(", "),
            text = if note.text.is_empty() {
                "(none)"
            } else {
                &note.text
            }
        ))
    };
    match run() {
        Ok(line) => {
            println!("{line}");
            EXIT_SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            EXIT_OPERATIONAL_FAILURE
        }
    }
}

/// PRJ-11: `orion search` — see `Command::Search`.
pub fn search(
    dir: &std::path::Path,
    text: &str,
    tags: &[String],
    solver: Option<&str>,
    since: Option<&str>,
    until: Option<&str>,
    kind: Option<&str>,
) -> i32 {
    for date in [since, until].into_iter().flatten() {
        if let Some(problem) = crate::project_search::date_problem(date) {
            eprintln!("{}", ui_text::tr!("cli.error_4", problem = problem));
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if !dir.is_dir() {
        eprintln!("{}", ui_text::tr!("cli.error_the_folder_to_search_could"));
        return EXIT_OPERATIONAL_FAILURE;
    }
    let items = crate::project_search::index(dir);
    let query = crate::project_search::Query {
        text: text.to_string(),
        tags: tags.to_vec(),
        solver: solver.map(str::to_string),
        since: since.map(str::to_string),
        until: until.map(str::to_string),
        kind: kind.and_then(crate::project_search::Kind::parse),
    };
    print!(
        "{}",
        crate::project_search::results_text(&crate::project_search::search(&items, &query))
    );
    EXIT_SUCCESS
}

/// INT-15: prints a `cluster_cli` result: the text on stdout and exit 0, or the problem on
/// stderr and exit 2 (an invalid value) or 1 (the work failed).
pub fn print_cluster_result(result: Result<String, crate::cluster_cli::Failure>) -> i32 {
    match result {
        Ok(text) => {
            println!("{text}");
            EXIT_SUCCESS
        }
        Err((invalid, e)) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            if invalid {
                EXIT_INVALID_INVOCATION
            } else {
                EXIT_OPERATIONAL_FAILURE
            }
        }
    }
}

/// MIL-08: `orion study-derivatives` — see `Command::StudyDerivatives`.
#[allow(clippy::too_many_arguments)]
pub fn study_derivatives(
    study: &std::path::Path,
    out: &std::path::Path,
    sweep: &str,
    alpha_param: &str,
    beta_param: &str,
    alpha0: f64,
    beta0: f64,
    axes: &[String],
) -> i32 {
    use post_processing::axis_systems::AxisSystem;
    let results = match crate::study_results::read_study(study) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let request = crate::stability_derivatives::DerivativeRequest {
        sweep: sweep.to_string(),
        alpha_param: alpha_param.to_string(),
        beta_param: beta_param.to_string(),
        alpha0_deg: alpha0,
        beta0_deg: beta0,
        axes: axes
            .iter()
            .map(|a| match a.as_str() {
                "body" => AxisSystem::Body,
                "wind" => AxisSystem::Wind,
                _ => AxisSystem::Stability,
            })
            .collect(),
    };
    let groups = match crate::stability_derivatives::derivatives(&results, &request) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error_nothing_was_exported", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let references = results.cases.iter().find_map(|c| {
        run_control::polar::read_references(&study.join(&c.folder))
            .ok()
            .map(|r| (r.a_ref_m2, r.l_ref_m, r.cof_r_m))
    });
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = crate::stability_derivatives::csv(&groups, &request, references);
    if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_choose_a", name = name, e = e)
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!(
        "{}",
        ui_text::tr!("cli.study_derivatives_wrote", name = name)
    );
    EXIT_SUCCESS
}

// ADV-27 / MIL-11: the options both `export-loads` and `export-alder` take.
#[derive(clap::Args, Debug, Clone)]
pub struct LoadArgs {
    #[arg(help = ui_text::tr!("cli_args.load_args_patches_help"))]
    #[arg(long, value_name = "A,B", value_delimiter = ',')]
    pub patches: Vec<String>,
    #[arg(help = ui_text::tr!("cli_args.load_args_axis_help"))]
    #[arg(long, value_name = "AXIS", default_value = "y", value_parser = ["x", "y", "z"])]
    pub axis: String,
    #[arg(help = ui_text::tr!("cli_args.load_args_sections_help"))]
    #[arg(long, value_name = "N", default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=10000))]
    pub sections: u32,
    #[arg(help = ui_text::tr!("cli_args.load_args_label_help"))]
    #[arg(long, value_name = "NAME")]
    pub label: Option<String>,
}

impl LoadArgs {
    pub fn options(&self, surface: Option<String>) -> run_control::case_loads::LoadOptions {
        run_control::case_loads::LoadOptions {
            patches: self.patches.clone(),
            axis: run_control::case_loads::axis_index(&self.axis).unwrap_or(1),
            sections: self.sections as usize,
            label: self.label.clone(),
            surface,
        }
    }
}

fn make_parent_dir(out: &std::path::Path) -> Result<(), String> {
    match out.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => std::fs::create_dir_all(dir)
            .map_err(|e| ui_text::tr!("cli.error_could_not_create_the_output", e = e)),
        None => Ok(()),
    }
}

/// The probe signal `field`/`probe`/`component` of `case`: (times, values), or the exit code
/// after its error was printed.
fn probe_signal(
    case: &std::path::Path,
    field: &str,
    probe: usize,
    component: Option<&str>,
) -> Result<(Vec<f64>, Vec<f64>), i32> {
    use post_processing::probes;
    let sets = probes::probe_sets(case, field);
    let Some(set) = sets
        .iter()
        .find(|s| s.file_name().is_some_and(|n| n == "probes"))
        .or(sets.first())
    else {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_the_case_has_no_probes", field = field)
        );
        return Err(EXIT_OPERATIONAL_FAILURE);
    };
    let history = probes::read_probe_set(set, field).map_err(|e| {
        eprintln!("{}", ui_text::tr!("cli.error_nothing_was_written", e = e));
        EXIT_OPERATIONAL_FAILURE
    })?;
    let component = match component {
        Some("x") => Some(0),
        Some("y") => Some(1),
        Some("z") => Some(2),
        _ => None,
    };
    let Some(values) = history.signal(probe, component) else {
        eprintln!(
            "{}",
            ui_text::tr!(
                "cli.error_the_probes_output_has_probes",
                probes = history.probes.len(),
                probe = probe,
                saturating_sub = history.probes.len().saturating_sub(1)
            )
        );
        return Err(EXIT_INVALID_INVOCATION);
    };
    Ok((history.times, values))
}

/// PST-11: `orion compare` — see `Command::Compare`.
pub fn compare(
    first: &std::path::Path,
    second: &std::path::Path,
    out: Option<&std::path::Path>,
) -> i32 {
    use post_processing::{case_loader, run_compare, vtk_export::ExportMesh};
    use std::sync::atomic::AtomicBool;
    let name = |p: &std::path::Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "case".into())
    };
    let fail = |e: String| {
        eprintln!("{}", ui_text::tr!("cli.error_nothing_was_written", e = e));
        EXIT_OPERATIONAL_FAILURE
    };
    let mut loaded = Vec::new();
    for case in [first, second] {
        let fields = match case_loader::load_case(case, &AtomicBool::new(false)) {
            Ok(l) => l.fields,
            Err(e) => {
                return fail(ui_text::tr!(
                    "cli.the_results_of_could_not_be",
                    case = name(case),
                    e = format!("{:?}", e)
                ))
            }
        };
        let mesh = match ExportMesh::load(case) {
            Ok(m) => m,
            Err(e) => {
                return fail(ui_text::tr!(
                    "cli.the_mesh_of_could_not_be",
                    case = name(case),
                    e = e
                ))
            }
        };
        loaded.push((mesh, fields));
    }
    let (mesh, fields_b) = loaded.pop().expect("two runs");
    let (mesh_a, fields_a) = loaded.pop().expect("two runs");
    if let Err(e) = run_compare::same_mesh(&mesh_a, &mesh) {
        return fail(e);
    }
    let comparison = match run_compare::compare_fields(&fields_a, &fields_b, mesh.cell_count()) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(out) = out {
        let text =
            match post_processing::vtk_export::vtu_text(&mesh, &comparison.as_result_fields()) {
                Ok(t) => t,
                Err(e) => return fail(e),
            };
        if let Err(e) = make_parent_dir(out) {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
        if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_could_not_write_choose_a_2",
                    out = name(out),
                    e = e
                )
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    for d in &comparison.fields {
        // not-ui-text: machine-read stdout line
        println!("{} max_abs {:e} rms {:e}", d.name, d.max_abs, d.rms);
    }
    for (which, names) in [
        ("first", &comparison.only_in_first),
        ("second", &comparison.only_in_second),
    ] {
        if !names.is_empty() {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.note_only_the_run_wrote_not",
                    which = which,
                    names = names.join(", ")
                )
            );
        }
    }
    tracing::info!(
        "compare: {} fields over {} cells",
        comparison.fields.len(),
        comparison.cell_count
    );
    EXIT_SUCCESS
}

/// MSH-02: `orion o-grid` — see `Command::OGrid`.
pub fn o_grid(case: &std::path::Path, grid: &meshing::block_mesh::OGrid, overwrite: bool) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::o_grid_cylinder(grid),
        overwrite,
        "o-grid",
    )
}

/// MSH-06: `orion airfoil-grid` — see `Command::AirfoilGrid`.
pub fn airfoil_grid(
    case: &std::path::Path,
    grid: &meshing::block_mesh::AirfoilOGrid,
    xz_plane: bool,
    overwrite: bool,
) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::o_grid_airfoil(grid).map(|m| {
            if xz_plane {
                m.turned_into_xz_plane()
            } else {
                m
            }
        }),
        overwrite,
        "airfoil-grid",
    )
}

/// MSH-07: `orion wedge-pipe` — see `Command::WedgePipe`.
pub fn wedge_pipe(
    case: &std::path::Path,
    pipe: &meshing::block_mesh::WedgePipe,
    overwrite: bool,
) -> i32 {
    write_block_mesh(
        case,
        meshing::block_mesh::wedge_pipe(pipe),
        overwrite,
        "wedge-pipe",
    )
}

/// Writes CASE/system/blockMeshDict (refusing to replace one without `overwrite`) and prints
/// the blocks and cells.
fn write_block_mesh(
    case: &std::path::Path,
    mesh: Result<meshing::block_mesh::BlockMesh, String>,
    overwrite: bool,
    what: &str,
) -> i32 {
    let mesh = match mesh {
        Ok(m) => m,
        Err(why) => {
            eprintln!("{}", ui_text::tr!("cli.error_6", why = why));
            return 1;
        }
    };
    let dict = case.join("system").join("blockMeshDict");
    if dict.exists() && !overwrite {
        eprintln!("{}", ui_text::tr!("cli.error_the_case_already_has_system"));
        return 1;
    }
    if let Err(e) = std::fs::create_dir_all(case.join("system"))
        .and_then(|()| std::fs::write(&dict, mesh.dict_text()))
    {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_system", kind = e.kind())
        );
        return 1;
    }
    let cells: u64 = mesh
        .blocks
        .iter()
        .map(|b| b.cells.iter().map(|&c| u64::from(c)).product::<u64>())
        .sum();
    println!("system/blockMeshDict");
    // not-ui-text: machine-read stdout line
    println!("blocks {} cells {cells}", mesh.blocks.len());
    tracing::info!("{what}: {} blocks, {cells} cells", mesh.blocks.len());
    0
}

/// What `orion average` reads.
pub struct AverageArgs<'a> {
    pub from: Option<f64>,
    pub field: Option<&'a str>,
    pub probe: usize,
    pub component: Option<&'a str>,
}

/// PST-09: `orion average` — see `Command::Average`.
pub fn average(case: &std::path::Path, args: &AverageArgs) -> i32 {
    use run_control::averaging_start::{suggest, AveragingStart};
    use run_control::time_average::time_average;
    let signals: Vec<(String, Vec<f64>, Vec<f64>)> = match args.field {
        Some(field) => match probe_signal(case, field, args.probe, args.component) {
            Ok((t, v)) => vec![(format!("{field}[{}]", args.probe), t, v)],
            Err(code) => return code,
        },
        None => {
            let samples = run_control::force_coeffs::find_force_coeffs_file(case)
                .and_then(|f| run_control::force_coeffs::read_force_coeffs_samples(&f))
                .unwrap_or_default();
            if samples.is_empty() {
                eprintln!("{}", ui_text::tr!("cli.error_the_case_has_no_forcecoeffs"));
                return EXIT_OPERATIONAL_FAILURE;
            }
            let t: Vec<f64> = samples.iter().map(|s| s.time).collect();
            vec![
                (
                    "CD".into(),
                    t.clone(),
                    samples.iter().map(|s| s.cd).collect(),
                ),
                (
                    "CL".into(),
                    t.clone(),
                    samples.iter().map(|s| s.cl).collect(),
                ),
                (
                    ui_text::tr!("cli.cm").into(),
                    t,
                    samples.iter().map(|s| s.cm).collect(),
                ),
            ]
        }
    };
    let from = match args.from {
        Some(from) => from,
        None => match suggest(&signals[0].1, &signals[0].2) {
            AveragingStart::Settled {
                suggested_start, ..
            } => suggested_start,
            AveragingStart::NotSettled(why) => {
                eprintln!(
                    "{}",
                    ui_text::tr!("cli.error_no_averaging_start_can_be", why = why)
                );
                return EXIT_OPERATIONAL_FAILURE;
            }
        },
    };
    let mut lines = Vec::new();
    for (name, times, values) in &signals {
        match time_average(times, values, from) {
            Ok(a) => {
                if lines.is_empty() {
                    // not-ui-text: machine-read stdout line
                    lines.push(format!("from {:e}", a.start));
                }
                // not-ui-text: machine-read stdout line
                lines.push(format!("{name} mean {:e} rms {:e}", a.mean, a.rms));
            }
            Err(e) => {
                eprintln!("{}", ui_text::tr!("cli.error_8", name = name, e = e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
    }
    for line in &lines {
        println!("{line}");
    }
    tracing::info!("average: {} signals from {from:e} s", signals.len());
    EXIT_SUCCESS
}

/// What `orion spectrum` reads.
pub struct SpectrumArgs<'a> {
    pub field: &'a str,
    pub probe: usize,
    pub component: Option<&'a str>,
    pub from: Option<f64>,
}

/// PST-10: `orion spectrum` — see `Command::Spectrum`.
pub fn spectrum(case: &std::path::Path, out: &std::path::Path, args: &SpectrumArgs) -> i32 {
    use post_processing::spectrum;
    let fail = |e: String| {
        eprintln!("{}", ui_text::tr!("cli.error_nothing_was_written", e = e));
        EXIT_OPERATIONAL_FAILURE
    };
    let (times, values) = match probe_signal(case, args.field, args.probe, args.component) {
        Ok(signal) => signal,
        Err(code) => return code,
    };
    let from = args.from.unwrap_or(f64::NEG_INFINITY);
    let (times, values): (Vec<f64>, Vec<f64>) = times
        .iter()
        .zip(values)
        .filter(|(t, _)| **t >= from)
        .map(|(t, v)| (*t, v))
        .unzip();
    let s = match spectrum::amplitude_spectrum(&times, &values) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    if let Err(e) = make_parent_dir(out) {
        eprintln!("{e}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Err(e) = project_store::atomic_write::atomic_write(out, s.to_csv().as_bytes()) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_choose_a_3", name = name, e = e)
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{name}");
    // not-ui-text: machine-read stdout line
    println!("peak_hz {:e}", s.peak_hz);
    // not-ui-text: machine-read stdout line
    println!("peak_amplitude {:e}", s.peak_amplitude);
    tracing::info!(
        "spectrum: {} samples, peak {:.6e} Hz",
        times.len(),
        s.peak_hz
    );
    EXIT_SUCCESS
}

/// ADV-27 / MIL-11: `orion export-loads` — see `Command::ExportLoads`.
pub fn export_loads(case: &std::path::Path, out: &std::path::Path, args: &LoadArgs) -> i32 {
    let loads = match run_control::case_loads::case_loads(case, &args.options(None)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error_nothing_was_exported", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let stamp = match cli_export_stamp(case) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let stem = out
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned()) // path-ok: the file stem only
        .unwrap_or_else(|| "loads".into());
    let sections_out = out.with_file_name(format!("{stem}-sections.csv"));
    if sections_out == out {
        eprintln!("{}", ui_text::tr!("cli.error_out_must_not_be_named"));
        return EXIT_INVALID_INVOCATION;
    }
    if let Err(e) = make_parent_dir(out) {
        eprintln!("{e}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    let name_of = |p: &std::path::Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    for (path, text) in [
        (out, stamp.csv(&loads.face_csv())),
        (sections_out.as_path(), stamp.csv(&loads.section_csv())),
    ] {
        if let Err(e) = project_store::atomic_write::atomic_write(path, text.as_bytes()) {
            eprintln!(
                "{}",
                ui_text::tr!(
                    "cli.error_could_not_write_choose_a_4",
                    path = name_of(path),
                    e = e
                )
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    println!("{}", name_of(out));
    println!("{}", name_of(&sections_out));
    tracing::info!(
        "export-loads: wrote {} and {}",
        name_of(out),
        name_of(&sections_out)
    );
    EXIT_SUCCESS
}

/// ORN-C-008: `orion export-alder` — see `Command::ExportAlder`.
pub fn export_alder(
    case: &std::path::Path,
    out: &std::path::Path,
    args: &LoadArgs,
    surface: Option<String>,
) -> i32 {
    let producer = run_control::alder_export::Producer {
        orion_version: env!("CARGO_PKG_VERSION"),
    };
    let text = match run_control::alder_export::alder_exchange_toml(
        case,
        &producer,
        &args.options(surface),
    ) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error_nothing_was_exported", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let text = match cli_export_stamp(case) {
        Ok(stamp) => stamp.csv(&text),
        Err(e) => {
            eprintln!("{e}");
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_could_not_create_the_output", e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    }
    if let Err(e) = project_store::atomic_write::atomic_write(out, text.as_bytes()) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_write_choose_a_3", name = name, e = e)
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    println!("{name}");
    tracing::info!("export-alder: wrote {name}");
    EXIT_SUCCESS
}

/// ORN-C-005: `orion export-polar` — see `Command::ExportPolar`.
pub fn export_polar(cases: &[std::path::PathBuf], out: &std::path::Path) -> i32 {
    use run_control::polar;
    let dirs = polar_case_dirs(cases);
    let mut points = Vec::with_capacity(dirs.len());
    let mut markings = Vec::with_capacity(dirs.len());
    let mut failed = false;
    for dir in &dirs {
        match project_store::marking::HandlingMarking::for_case_dir(dir) {
            Ok(m) => markings.push(m),
            Err(e) => {
                eprintln!("{}", marking_unreadable(&e));
                return EXIT_OPERATIONAL_FAILURE;
            }
        }
        match polar::read_case_point(dir) {
            Ok(p) => points.push(p),
            Err(e) => {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                eprintln!("{}", ui_text::tr!("cli.error_case", name = name, e = e));
                failed = true;
            }
        }
    }
    if failed {
        eprintln!("{}", ui_text::tr!("cli.no_polar_files_were_written_fix"));
        return EXIT_OPERATIONAL_FAILURE;
    }
    // MIL-07: one marking for the polar files, from every case's project.
    let marking = match project_store::marking::HandlingMarking::combine(&markings) {
        Ok(m) => m,
        Err(problem) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_no_polar_files_were_written", problem = problem)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let polar = polar::build_polar(points);
    let created = rfc3339(std::time::SystemTime::now());
    // MIL-03: the WSL2 distribution is the one chosen in Settings > OpenFOAM, when saved.
    let saved: Option<SavedState> =
        crate::state_file::StateFile::in_app_data().and_then(|f| f.load());
    let distribution = saved.and_then(|s| s.openfoam.chosen.map(|i| i.distribution));
    let producer = polar::Producer {
        orion_version: env!("CARGO_PKG_VERSION"),
        build_id: crate::BUILD_ID,
        wsl_distribution: distribution.as_deref(),
        created_utc: &created,
    };
    let mut files = vec![
        ("polar.csv", polar::polar_csv(&polar, &producer)),
        ("polar.json", polar::polar_json(&polar, &producer)),
    ];
    if let Some(text) = polar::aero_cfd_toml(&polar, &producer) {
        files.push(("aero_cfd.toml", text));
    } else if let Some(fit) = polar.fit.filter(|f| !polar::avides_accepts(f)) {
        eprintln!(
            "{}",
            ui_text::tr!(
                "cli.warning_the_fitted_polar_cd0_k1",
                cd0 = format!("{:.5}", fit.cd0),
                k1 = format!("{:.5}", fit.k1)
            )
        );
    }
    for w in &polar.warnings {
        eprintln!("{}", ui_text::tr!("cli.warning", w = w));
    }
    let files: Vec<(&str, String)> = files
        .into_iter()
        .map(|(name, text)| (name, mark_polar_file(name, &text, &marking)))
        .collect();
    if let Err(e) = std::fs::create_dir_all(out) {
        eprintln!(
            "{}",
            ui_text::tr!("cli.error_could_not_create_the_output", e = e)
        );
        return EXIT_OPERATIONAL_FAILURE;
    }
    for (name, text) in &files {
        if let Err(e) = project_store::atomic_write::atomic_write(&out.join(name), text.as_bytes())
        {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_could_not_write_choose_a_3", name = name, e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
        println!("{name}");
    }
    tracing::info!(
        "export-polar: {} cases, fit {}",
        polar.points.len(),
        if polar.fit.is_some() { "yes" } else { "no" }
    );
    EXIT_SUCCESS
}

/// MIL-07: a polar file with the marking — `# ` lines in CSV and TOML, a `"marking"` list of
/// lines in JSON. Unchanged with no marking.
pub fn mark_polar_file(
    name: &str,
    text: &str,
    marking: &project_store::marking::HandlingMarking,
) -> String {
    if marking.is_empty() {
        return text.to_string();
    }
    if name.ends_with(".json") {
        if let Ok(serde_json::Value::Object(mut map)) = serde_json::from_str(text) {
            map.insert("marking".to_string(), serde_json::json!(marking.lines()));
            let mut out = serde_json::to_string_pretty(&serde_json::Value::Object(map))
                .unwrap_or_else(|_| text.to_string());
            out.push('\n');
            return out;
        }
    }
    marking.mark_text(text, "# ")
}

/// TOR-01-wCJb3Tc: the one stdout line a case produces — `<case>: completed` or
/// `<case>: failed`, nothing else. Every diagnostic and progress line goes to stderr.
pub fn result_line(case: &run_control::sweep::CaseOutcome) -> String {
    format!(
        "{}: {}",
        case_name(&case.dir),
        if case.failed { "failed" } else { "completed" }
    )
}

fn case_name(dir: &std::path::Path) -> String {
    dir.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("case")
        .to_string()
}

/// TOR-01-wCJb3Tc: the stderr progress line for one sweep event.
pub fn progress_line(event: &run_control::sweep::SweepProgress) -> String {
    use run_control::sweep::SweepProgress;
    match event {
        // not-ui-text: machine-read stdout line
        SweepProgress::Started { dir, .. } => format!("{}: started", case_name(dir)),
        SweepProgress::Finished(outcome) => match (&outcome.failure, outcome.failed) {
            // not-ui-text: machine-read stdout line
            (Some(why), true) => format!("{}: failed ({why})", case_name(&outcome.dir)),
            // not-ui-text: machine-read stdout line
            (None, true) => format!("{}: failed", case_name(&outcome.dir)),
            (_, false) if outcome.converged => {
                // not-ui-text: machine-read stdout line
                format!("{}: completed (converged)", case_name(&outcome.dir))
            }
            // not-ui-text: machine-read stdout line
            (_, false) => format!("{}: completed (not converged)", case_name(&outcome.dir)),
        },
    }
}

/// TOR-06-CGM1u0g: the refusal text when the project file `<dir>/<name>.orion.json` marks
/// its mesh out of date (it names the change and the next action, exactly as the GUI's refused
/// Run does); `None` when the mesh is current, or the project has no readable project file.
pub fn out_of_date_mesh_refusal(
    project_dir: &std::path::Path,
    project_name: &str,
) -> Option<String> {
    let path = project_store::project_file::project_file_path(project_dir, project_name);
    let (state, _) =
        project_store::autosave::load_stamped::<crate::project_state::ProjectState>(&path).ok()?;
    state.mesh.out_of_date.map(|mark| mark.refusal_text())
}

/// TOR-04-QSCqMYm / TOR-04-UKZ58Gn / TOR-04-dOtQK8Z / TOR-01-wCJb3Tc / TOR-01-3Vko3rn:
/// validates the sweep script, generates one case variant per combination (each with its own
/// parameter values written into its dictionaries), runs them respecting the configured
/// concurrency limit (one failure never stops the rest), prints exactly one result line per case
/// to stdout (`result_line` — nothing else; progress and diagnostics go to stderr), records
/// every case in the named project's Run History, and returns the exit code: 0 when every
/// case ran to completion (converged or not); 1 when any case failed, timed out or was cancelled (`unfinished_cases_message`), or on a setup failure (the case
/// variants could not be made); 2 for an invalid invocation (the sweep file missing or
/// invalid). TOR-04-dOtQK8Z.
///
/// INT-02 / INT-03: scripted automation from the command line, with no GUI.
pub fn run_script(file: &str, options: &HeadlessOptions) -> i32 {
    let sweep_path = std::path::Path::new(file);
    let sweep = match run_control::sweep::parse_sweep_file(sweep_path) {
        Ok(sweep) => sweep,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_INVALID_INVOCATION;
        }
    };

    // Epic czhzI0d (TOR-06-CGM1u0g): a project whose mesh a suppression or roll-back made out of
    // date is not run — same refusal text as the GUI's Run, nothing written or started.
    if let Some(refusal) = out_of_date_mesh_refusal(&sweep.project_dir, &sweep.project_name) {
        eprintln!("{}", ui_text::tr!("cli.error_9", refusal = refusal));
        return EXIT_OPERATIONAL_FAILURE;
    }

    // Epic 5VCJdAl: the installation is settled before anything is written or started.
    let saved: SavedState = match &options.app_state {
        Some(path) => crate::state_file::StateFile::at(path).load(),
        None => crate::state_file::StateFile::in_app_data().and_then(|f| f.load()),
    }
    .unwrap_or_default();
    let probe: Box<dyn wsl2_bridge::installation::InstallationProbe> =
        test_probe(options).unwrap_or_else(|| Box::new(wsl2_bridge::installation::WslProbe));
    let installation =
        match resolve_installation(options.openfoam.as_deref(), &saved.openfoam, &*probe) {
            Ok(installation) => installation,
            Err(refusal) => {
                eprintln!("{}", refusal.message);
                return refusal.exit_code;
            }
        };
    eprintln!(
        "{}",
        ui_text::tr!(
            "cli.using_in_wsl2_distribution",
            // path-ok: the OpenFOAM folder inside WSL2, not a Windows path
            installation = installation.display(),
            distribution = installation.distribution
        )
    );

    eprintln!(
        "{}",
        ui_text::tr!(
            "cli.starting_sweep_case_s_concurrency",
            combinations = sweep.combinations.len(),
            concurrency = sweep.concurrency
        )
    );

    let sweep_stem = sweep_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("sweep")
        .to_string();
    let variants_dir = match variants_dir_for(sweep_path, &sweep_stem) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!(
                "{}",
                ui_text::tr!("cli.error_could_not_resolve_the_folder", file = file, e = e)
            );
            return EXIT_OPERATIONAL_FAILURE;
        }
    };
    let variants = match run_control::sweep::generate_case_variants(&sweep, &variants_dir) {
        Ok(variants) => variants,
        Err(e) => {
            eprintln!("{}", ui_text::tr!("cli.error", e = e));
            return EXIT_OPERATIONAL_FAILURE;
        }
    };

    let on_progress =
        |event: run_control::sweep::SweepProgress| eprintln!("{}", progress_line(&event));
    let bridge_installation = installation.clone();
    let concurrent = concurrent_cases(sweep.concurrency, variants.len());
    let pre_solve: run_control::sweep::PreSolve =
        std::sync::Arc::new(move |case_dir, installation, backend, stop| {
            headless_mesh(case_dir, installation, backend, concurrent, stop)
        });
    // Issue #92: Ctrl+C and the sweep's case timeout stop the cases cleanly.
    let control = run_control::sweep::SweepControl {
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        case_timeout: sweep.case_timeout,
        cores: sweep.cores_per_case,
        // PHY-39: each case's inputs go into the project's own store.
        inputs_store: Some((sweep.project_dir.clone(), sweep.project_name.clone())),
        // RUN-13: the divergence guard is on by default, as it is in the GUI.
        divergence_guard: Some(run_control::divergence::DivergenceGuard::default()),
        wall_time_limit: None,
        memory_limit: sweep.memory_cap,
    };
    install_ctrl_c(std::sync::Arc::clone(&control.cancel));
    if let Some(timeout) = sweep.case_timeout {
        eprintln!(
            "{}",
            ui_text::tr!(
                "cli.each_case_is_stopped_if_it",
                as_secs_f64 = timeout.as_secs_f64() / 60.0
            )
        );
    }
    let report = match stub_sweep(
        &variants,
        sweep.concurrency,
        &installation,
        options,
        on_progress,
        &control,
    ) {
        Some(report) => report,
        None => run_control::sweep::run_sweep_controlled(
            &variants,
            sweep.concurrency,
            &installation,
            move |_index| {
                Box::new(wsl2_bridge::Wsl2Bridge::for_installation(
                    &bridge_installation,
                ))
            },
            on_progress,
            pre_solve,
            &control,
        ),
    };

    let mut cases = report.cases.clone();
    cases.sort_by_key(|c| c.index);
    // Full-app test item 8: in a terminal, stderr has already shown each case's result line
    // ("case-0001: completed (converged)"), so repeating it on stdout reads as every case
    // finishing twice. When either stream goes to a file or a pipe, the stdout lines are written
    // as always (TOR-01-wCJb3Tc).
    use std::io::IsTerminal;
    let both_on_terminal = std::io::stdout().is_terminal() && std::io::stderr().is_terminal();
    for case in &cases {
        if !both_on_terminal {
            println!("{}", result_line(case));
        }
    }
    eprintln!(
        "{}",
        ui_text::tr!(
            "cli.sweep_finished_completed_converged_failed",
            completed = report.completed,
            converged = report.converged,
            failed = report.failed,
            total = report.total
        )
    );

    if let Err(e) = record_headless_history(&sweep, &sweep_stem, &script_name(sweep_path), &cases) {
        // The sweep itself ran (its exit code stands); only its history entry could not be saved.
        eprintln!(
            "{}",
            ui_text::tr!("cli.warning_the_sweep_s_runs_could", e = e)
        );
    }

    if let Some(message) = unfinished_cases_message(&cases) {
        eprintln!("{message}");
        return EXIT_OPERATIONAL_FAILURE;
    }
    EXIT_SUCCESS
}

/// TOR-04-dOtQK8Z: when any case failed (its mesh failed the quality gate, its solver crashed
/// or could not start), timed out, was cancelled by Ctrl+C or never started because of it —
/// the stderr error that goes with exit 1, naming how many of each and the next action. `None`
/// when every case ran to completion (the sweep exits 0, converged or not).
pub fn unfinished_cases_message(cases: &[run_control::sweep::CaseOutcome]) -> Option<String> {
    use run_control::sweep::CaseStop;
    let count = |stop: CaseStop| cases.iter().filter(|c| c.stopped == Some(stop)).count();
    let failed = cases
        .iter()
        .filter(|c| c.failed && c.stopped.is_none())
        .count();
    let (timed_out, cancelled, not_started) = (
        count(CaseStop::TimedOut),
        count(CaseStop::Cancelled),
        count(CaseStop::NotStarted),
    );
    if failed + timed_out + cancelled + not_started == 0 {
        return None;
    }
    let mut parts = Vec::new();
    if failed > 0 {
        parts.push(ui_text::tr!("cli.failed", failed = failed));
    }
    if timed_out > 0 {
        parts.push(ui_text::tr!("cli.timed_out", timed_out = timed_out));
    }
    if cancelled > 0 {
        parts.push(ui_text::tr!(
            "cli.cancelled_by_ctrl_c",
            cancelled = cancelled
        ));
    }
    if not_started > 0 {
        parts.push(ui_text::tr!("cli.not_started", not_started = not_started));
    }
    let next = if timed_out > 0 {
        ui_text::tr!("cli.check_the_timed_out_cases_or")
    } else if failed > 0 {
        ui_text::tr!("cli.fix_the_failed_cases_their_mesh")
    } else {
        ui_text::tr!("cli.run_the_sweep_again_to_finish")
    };
    Some(ui_text::tr!(
        "cli.error_the_sweep_did_not_run",
        parts = parts.join(", "),
        next = next
    ))
}

/// Issue #92: the first Ctrl+C sets `cancel` — the sweep stops its running cases (and their
/// OpenFOAM processes), starts no more, prints its results and exits 1. A second Ctrl+C quits
/// at once.
fn install_ctrl_c(cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let result = ctrlc::set_handler(move || {
        if cancel.swap(true, std::sync::atomic::Ordering::SeqCst) {
            eprintln!("{}", ui_text::tr!("cli.error_a_second_ctrl_c_quit"));
            std::process::exit(EXIT_OPERATIONAL_FAILURE);
        }
        eprintln!("{}", ui_text::tr!("cli.ctrl_c_stopping_the_running_cases"));
    });
    if let Err(e) = result {
        eprintln!("{}", ui_text::tr!("cli.warning_ctrl_c_could_not_be", e = e));
    }
}

/// The CLI tests' fixture probe (`--stub-installations`, or the stub sweep's own machine: v2406
/// in "Ubuntu"). Debug builds only — a release build always asks WSL2.
#[cfg(debug_assertions)]
fn test_probe(
    options: &HeadlessOptions,
) -> Option<Box<dyn wsl2_bridge::installation::InstallationProbe>> {
    match (&options.stub_installations, options.stub_backend) {
        (Some(spec), _) => Some(Box::new(fixture_probe(spec))),
        (None, true) => Some(Box::new(fixture_probe(
            "Ubuntu|v2406|/usr/lib/openfoam/openfoam2406",
        ))),
        (None, false) => None,
    }
}

#[cfg(not(debug_assertions))]
fn test_probe(
    _options: &HeadlessOptions,
) -> Option<Box<dyn wsl2_bridge::installation::InstallationProbe>> {
    None
}

/// The fixed, deterministic stub sweep the CLI tests run against (`--stub-backend`): the first
/// case's distribution is unreachable, every other case runs to completion. Debug builds only.
#[cfg(debug_assertions)]
fn stub_sweep(
    variants: &[std::path::PathBuf],
    concurrency: usize,
    installation: &wsl2_bridge::OpenFoamInstallation,
    options: &HeadlessOptions,
    on_progress: impl Fn(run_control::sweep::SweepProgress) + Send + Sync + 'static,
    control: &run_control::sweep::SweepControl,
) -> Option<run_control::sweep::SweepReport> {
    if !options.stub_backend {
        return None;
    }
    let unreachable = installation.distribution.clone();
    let outcomes: Option<Vec<String>> = options
        .stub_outcomes
        .as_ref()
        .map(|list| list.split(',').map(|s| s.trim().to_string()).collect());
    Some(run_control::sweep::run_sweep_controlled(
        variants,
        concurrency,
        installation,
        move |index| {
            let outcome = match &outcomes {
                Some(list) => list.get(index).map(String::as_str).unwrap_or("complete"),
                None if index == 0 => "fail",
                None => "complete",
            };
            match outcome {
                "fail" => Box::new(stub_backend::StubBackend::forced_unreachable(&unreachable)),
                "hang" => Box::new(stub_backend::StubBackend::new().with_keeps_running()),
                _ => Box::new(stub_backend::StubBackend::new().with_exit_code(0)),
            }
        },
        on_progress,
        std::sync::Arc::new(|_, _, _, _| Ok(None)),
        control,
    ))
}

#[cfg(not(debug_assertions))]
fn stub_sweep(
    _variants: &[std::path::PathBuf],
    _concurrency: usize,
    _installation: &wsl2_bridge::OpenFoamInstallation,
    _options: &HeadlessOptions,
    _on_progress: impl Fn(run_control::sweep::SweepProgress) + Send + Sync + 'static,
    _control: &run_control::sweep::SweepControl,
) -> Option<run_control::sweep::SweepReport> {
    None
}

/// TOR-04-MVwrYN1 / TOR-04-b7idm8a / TOR-04-bUeOlDv: before a headless case's solver, a case
/// that has no mesh yet (no `constant/polyMesh/faces`) but has a `system/blockMeshDict` is
/// meshed in the resolved installation, its whole log written to `<case>/mesh.log`: with a
/// `system/snappyHexMeshDict` (an app-written case) by the same mesher the Mesh Workspace uses
/// (`meshing::runner::run_mesh_sequence`, on the same default core count); without one (a
/// blockMesh-only case such as pitzDaily, issue #94) by blockMesh then checkMesh
/// (`run_block_mesh_sequence`). A case with no mesh is refused, naming the fix, when it has
/// no `system/blockMeshDict`, or when its only mesh is decomposed (`processor<N>` folders),
/// which meshing would delete (PR #106 review). The mesh must then pass the same
/// quality gate the GUI applies (`MeshRunOutcome::passes_quality_gate`), or the case fails —
/// naming the failing stage or check — and its solver never starts.
///
/// Meshing first clears the case's previous mesh (`runner::clear_previous_mesh`): the
/// `constant/polyMesh` folder and every `processor<N>` folder, including a parallel run's
/// unreconstructed results. The `run-script` help says so.
///
/// Issue #93: `concurrent_cases` is how many cases mesh at once. The snappy mesher gets
/// `mesh_cores_per_case` of the default core count, so concurrent cases share the cores rather
/// than each taking them all.
pub fn headless_mesh(
    case_dir: &std::path::Path,
    installation: &wsl2_bridge::OpenFoamInstallation,
    backend: &mut dyn wsl2_bridge::Backend,
    concurrent_cases: usize,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Option<std::path::PathBuf>, String> {
    if has_poly_mesh(&case_dir.join("constant/polyMesh")) {
        return Ok(None);
    }
    // PR #106 review: a decomposed mesh is a mesh. Meshing would clear the processor folders
    // (`clear_previous_mesh`) and any unreconstructed results in them, so it is refused.
    if let Some(folder) = decomposed_mesh_folder(case_dir) {
        return Err(ui_text::tr!("cli.the_case_has_no_mesh_in", folder = folder));
    }
    let has_snappy_dict = case_dir.join("system/snappyHexMeshDict").is_file();
    if !case_dir.join("system/blockMeshDict").is_file() {
        // blockMesh reads system/blockMeshDict (both versions); an OpenFOAM 11 tutorial whose
        // Allrun passes `-dict $FOAM_TUTORIALS/resources/blockMesh/<name>` has none in the case.
        return Err(ui_text::tr!("cli.the_case_has_no_mesh_and").to_string());
    }
    // What the user fixes when the mesh fails: the app's Mesh Workspace settings for a case it
    // wrote (snappy), the case's own blockMeshDict for a blockMesh-only case.
    let (fix_stage, fix_check) = if has_snappy_dict {
        (
            ui_text::tr!("cli.fix_the_mesh_settings_in_the"),
            ui_text::tr!("cli.improve_the_mesh_in_the_app"),
        )
    } else {
        (
            ui_text::tr!("cli.fix_system_blockmeshdict"),
            ui_text::tr!("cli.improve_system_blockmeshdict"),
        )
    };
    let mut outcome = if has_snappy_dict {
        // The same default core count the Mesh Workspace starts from (physical cores − 1,
        // TOR-02-beIdTso), shared between the cases meshing at once (issue #93); a machine that
        // cannot report its cores fails the case, never a guess.
        let default_cores = wsl2_bridge::detected_default_core_count()
            .map_err(|e| ui_text::tr!("cli.the_meshing_core_count_could_not", e = e))?;
        let cores = mesh_cores_per_case(default_cores, concurrent_cases);
        meshing::runner::run_mesh_sequence(backend, installation, case_dir, cores, stop)
    } else {
        // Issue #94: a blockMesh-only case (the pitzDaily tutorial) — blockMesh, then the
        // same checkMesh quality gate.
        meshing::runner::run_block_mesh_sequence(backend, installation, case_dir, stop)
    };
    // TOR-02-EioUsOx / TOR-02-JUj2d4X: the same "Named patches" check the Mesh Workspace adds —
    // every patch the case's geometry names must end up with faces in the mesh.
    if outcome.stage_failed.is_none() && !outcome.cancelled && !outcome.checks.is_empty() {
        let named = meshing::patch_faces::named_patches_in_case(case_dir)
            .map_err(|e| ui_text::tr!("cli.the_case_s_named_patches_could", e = e))?;
        if let Some(check) = meshing::patch_faces::named_patches_check(case_dir, &named) {
            outcome.checks.push(check);
        }
    }
    let log_path = case_dir.join("mesh.log");
    std::fs::write(&log_path, &outcome.log_text)
        .map_err(|e| ui_text::tr!("cli.could_not_write_mesh_log_in", e = e))?;
    if outcome.cancelled {
        // Issue #92: the case's stop flag (timeout or Ctrl+C) stopped the mesher's process;
        // the sweep names which one.
        return Err(ui_text::tr!("cli.meshing_was_stopped_see_mesh_log").to_string());
    }
    if let Some(stage) = outcome.stage_failed {
        return Err(ui_text::tr!(
            "cli.meshing_failed_at_see_mesh_log",
            program = stage.program(),
            fix_stage = fix_stage
        ));
    }
    if !outcome.passes_quality_gate() {
        // A failure no override can clear (Named patches, TOR-02-JUj2d4X) is the one to fix
        // first, so it is named ahead of any other failed check.
        let blocking = outcome
            .checks
            .iter()
            .find(|c| !c.passed && c.overridable_blocked);
        return Err(match blocking.or_else(|| outcome.first_failed_check()) {
            // A check with its own problem text (Named patches) names the patch and the fix.
            Some(check) if check.problem.is_some() => ui_text::tr!(
                "cli.the_mesh_failed_the_quality_check",
                check = check.name,
                problem = check.problem.as_deref().unwrap_or_default()
            ),
            Some(check) => ui_text::tr!(
                "cli.the_mesh_failed_the_quality_check_2",
                check = check.name,
                value_text = check.value_text,
                limit = check.limit,
                fix_check = fix_check
            ),
            None => ui_text::tr!(
                "cli.the_mesh_quality_report_could_not",
                fix_check = fix_check
            ),
        });
    }
    Ok(Some(log_path))
}

/// Whether `poly_mesh` (a `constant/polyMesh` folder) holds a mesh: its `faces` file, plain or
/// compressed.
fn has_poly_mesh(poly_mesh: &std::path::Path) -> bool {
    poly_mesh.join("faces").is_file() || poly_mesh.join("faces.gz").is_file()
}

/// PR #106 review: the first `processor<N>` (or collated `processors<N>`) folder of the case
/// that holds a decomposed mesh, by name.
fn decomposed_mesh_folder(case_dir: &std::path::Path) -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir(case_dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let digits = name
                .strip_prefix("processors")
                .or_else(|| name.strip_prefix("processor"))?;
            let numbered = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
            (numbered && has_poly_mesh(&entry.path().join("constant/polyMesh"))).then_some(name)
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Issue #93: the cores one headless case meshes on when `concurrent_cases` cases mesh at once —
/// the machine's default meshing core count (physical cores − 1) divided between them, rounded
/// down, and never less than 1 (one core meshes serially, issue #80). The sweep's cases together
/// never exceed the default.
pub fn mesh_cores_per_case(default_cores: u32, concurrent_cases: usize) -> u32 {
    let cases = u32::try_from(concurrent_cases.max(1)).unwrap_or(u32::MAX);
    (default_cores / cases).max(1)
}

/// How many of a sweep's cases run (and so mesh) at once: its concurrency limit, or fewer when
/// it has fewer cases than that.
pub fn concurrent_cases(concurrency: usize, cases: usize) -> usize {
    concurrency.min(cases).max(1)
}

/// TOR-01-3Vko3rn / TOR-01-WdZJz4m: the stderr text for an invalid command line — the problem
/// named (which option, command or argument), then the usage hint.
pub fn invalid_invocation_message(err: &clap::Error) -> String {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let context = |kind| match err.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        Some(ContextValue::Strings(v)) if !v.is_empty() => Some(v.join(", ")),
        _ => None,
    };
    let named = match err.kind() {
        ErrorKind::UnknownArgument => {
            context(ContextKind::InvalidArg).map(|a| ui_text::tr!("cli.unknown_option", a = a))
        }
        ErrorKind::InvalidSubcommand => context(ContextKind::InvalidSubcommand)
            .map(|c| ui_text::tr!("cli.unknown_command", c = c)),
        ErrorKind::MissingRequiredArgument => context(ContextKind::InvalidArg)
            .map(|a| ui_text::tr!("cli.missing_required_argument", a = a)),
        _ => None,
    };
    let problem = named.unwrap_or_else(|| {
        let rendered = err.render().to_string();
        let first = rendered
            .lines()
            .next()
            .unwrap_or(ui_text::tr!("cli.the_command_line_is_not_valid"));
        first.trim_start_matches("error: ").trim().to_string()
    });
    ui_text::tr!("cli.error_try_orion_help_for_usage", problem = problem)
}

/// Where a sweep's case variants are written: `<sweep folder>/<stem>-variants`, as a full
/// path. The real backend translates each case folder to a WSL path and refuses a relative
/// one, so `run-script sweep.toml` (a path relative to the current folder) must resolve here.
/// `std::path::absolute` keeps a plain `C:\...` path (no `\\?\` prefix, unlike `canonicalize`).
pub fn variants_dir_for(
    sweep_path: &std::path::Path,
    sweep_stem: &str,
) -> std::io::Result<std::path::PathBuf> {
    let absolute = std::path::absolute(sweep_path)?;
    let folder = absolute
        .parent()
        .ok_or_else(|| std::io::Error::other(ui_text::tr!("cli.the_sweep_file_has_no_parent")))?;
    Ok(folder.join(format!("{sweep_stem}-variants")))
}

/// The sweep file's own name (e.g. `sweep.toml`), as the Run History shows it.
fn script_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| ui_text::tr!("cli.the_sweep_file").to_string())
}

/// An RFC 3339 (UTC) timestamp for a `SystemTime`, in the same format the GUI records.
fn rfc3339(time: std::time::SystemTime) -> String {
    change_history::rfc3339_from_system_time(time)
}

/// TOR-04-5XAwmFI: a headless sweep's cases land in the named project's own Run History file
/// (`run_control::history::history_file_for_project` — exactly the file the GUI reads), each
/// with its own start time, case directory, and log, marked Headless.
pub fn record_headless_history(
    sweep: &run_control::sweep::SweepFile,
    sweep_stem: &str,
    script_name: &str,
    cases: &[run_control::sweep::CaseOutcome],
) -> std::io::Result<()> {
    use run_control::history::{history_file_for_project, RunHistory};
    let history_path = history_file_for_project(&sweep.project_dir, &sweep.project_name);
    let mut history = match RunHistory::load(&history_path) {
        Ok(history) => history,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => RunHistory::default(),
        Err(e) => return Err(e),
    };
    // Issue #92: a case the cancelled sweep never started has no run to record.
    let ran = cases
        .iter()
        .filter(|c| c.stopped != Some(run_control::sweep::CaseStop::NotStarted));
    for case in ran {
        history.push(headless_run_record(case, sweep_stem, script_name));
    }
    history.save(&history_path)
}

/// The Run History record of one headless case: a sweep's (`script_name` the sweep script) or,
/// F22, a case run from the Run queue. `id_stem` keeps ids unique across repeated runs.
pub(crate) fn headless_run_record(
    case: &run_control::sweep::CaseOutcome,
    id_stem: &str,
    script_name: &str,
) -> run_control::history::RunRecord {
    use run_control::history::{RunRecord, RunSource, RunStatusRecord};
    let started_at = rfc3339(case.started_at);
    let started_secs = case
        .started_at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    RunRecord {
        inputs: case.inputs.clone(),
        id: format!("{id_stem}-{}-{started_secs}", case_name(&case.dir)),
        started_at: started_at.clone(),
        status: if case.failed {
            RunStatusRecord::Failed
        } else if case.converged {
            RunStatusRecord::Converged
        } else {
            RunStatusRecord::Finished
        },
        source: RunSource::Headless(script_name.to_string()),
        log_path: case.log_path.clone(),
        locked: false,
        case_dir: Some(case.dir.clone()),
        final_iteration: None,
        solver_process: None,
        summary: headless_run_summary(case, &started_at),
    }
}

/// PRJ-05: a headless case's run summary, read from its solver log (the run ended when the log
/// was last written).
fn headless_run_summary(
    case: &run_control::sweep::CaseOutcome,
    started_at: &str,
) -> run_control::history::RunSummary {
    let Some(log_path) = case.log_path.as_deref() else {
        return run_control::history::RunSummary {
            mesh_cells: run_control::history::read_mesh_cell_count(&case.dir),
            ..Default::default()
        };
    };
    let log_text = std::fs::read_to_string(log_path).unwrap_or_default();
    let ended_at = std::fs::metadata(log_path)
        .and_then(|m| m.modified())
        .map(rfc3339)
        .unwrap_or_default();
    run_control::history::RunSummary::from_log(&log_text, &case.dir, started_at, &ended_at)
}

/// The `--app-data` folder made ready (created if it does not exist). A folder that cannot be
/// created, or a path that is a file, is an invalid invocation (exit 2): the message names the
/// folder (its name, never the whole path) and the fix.
pub fn prepare_app_data(dir: &std::path::Path) -> Result<(), String> {
    let name = dir.file_name().map_or_else(
        || ui_text::tr!("cli.the_folder").to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    if dir.exists() && !dir.is_dir() {
        return Err(ui_text::tr!("cli.error_app_data_is_a_file", name = name));
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| ui_text::tr!("cli.error_app_data_folder_could_not", name = name, e = e))
}

/// Parses argv, handling `--version`/`--help` via clap's own exit (stdout, code 0), and
/// printing a ORION-specific usage hint on any other parse failure before exiting 2.
///
/// Satisfies TOR-01-SXtfmvw (--version) and TOR-01-WdZJz4m (exit 2 on invalid invocation).
pub fn parse() -> Cli {
    use clap::FromArgMatches;
    let parsed = crate::cli_help::command()
        .try_get_matches()
        .and_then(|matches| Cli::from_arg_matches(&matches));
    match parsed {
        Ok(cli) => cli,
        Err(err) => {
            use clap::error::ErrorKind;
            match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    // clap already wrote the requested text to stdout; mirror its exit code.
                    print!("{err}");
                    std::process::exit(EXIT_SUCCESS);
                }
                _ => {
                    eprintln!("{}", invalid_invocation_message(&err));
                    std::process::exit(EXIT_INVALID_INVOCATION);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// ADV-37: `orion bend-case` writes the bend dictionary for turbulent water and refuses a
    /// laminar flow (exit 1) and an unknown fluid (exit 2).
    #[test]
    fn test_num_20_check_references_exit_codes() {
        assert_eq!(check_references(Some("6")), EXIT_SUCCESS);
        assert_eq!(check_references(None), EXIT_SUCCESS);
        assert_eq!(check_references(Some("8")), EXIT_INVALID_INVOCATION);
    }

    #[test]
    fn test_adv_37_bend_case_command_writes_the_case_and_refuses_bad_input() {
        let dir = std::env::temp_dir().join(format!("orion-bend-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let q = 2.0 * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        assert_eq!(
            bend_case(&dir, 0.05, 0.075, 0.5, 0.5, q, Some("water")),
            EXIT_SUCCESS
        );
        let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(dict.matches("hex (").count(), 15);
        let bad = std::env::temp_dir().join(format!("orion-bend-cli-bad-{}", std::process::id()));
        assert_eq!(
            bend_case(&bad, 0.05, 0.075, 0.5, 0.5, 1e-6, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            bend_case(&bad, 0.05, 0.075, 0.5, 0.5, q, Some("oil")),
            EXIT_INVALID_INVOCATION
        );
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-03: `orion gas-properties` writes the polynomial air file for enthalpy, refuses it
    /// for internal energy, and refuses an unknown model as an invalid invocation.
    #[test]
    fn test_adv_03_gas_properties_command() {
        let dir = std::env::temp_dir().join(format!("orion-gasprops-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            gas_properties("air-polynomial", &[300.0, 1000.0], "enthalpy", Some(&dir)),
            EXIT_SUCCESS
        );
        let text = std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(text.contains("transport       polynomial;"));
        assert_eq!(
            gas_properties("air-polynomial", &[300.0], "internal", None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            gas_properties("air-sutherland-fitted", &[300.0], "internal", None),
            EXIT_SUCCESS
        );
        assert_eq!(
            gas_properties("helium", &[300.0], "enthalpy", None),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// MSH-20: `orion shock-check` exits 2 for an unknown body and 1 for a case it cannot
    /// read or a Mach number with no shock.
    /// RUN-06: `orion decomposition-preview` parses, and refuses an invalid input before it
    /// touches OpenFOAM: fewer than 2 cores or an unknown method exit 2.
    #[test]
    fn test_run_06_decomposition_preview_arguments_and_exit_codes() {
        let cli = Cli::try_parse_from(["orion", "decomposition-preview", "case", "--cores", "4"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::DecompositionPreview { cores: 4, ref method, .. }) if method == "scotch"
        ));
        let case = std::path::Path::new("case");
        assert_eq!(
            decomposition_preview(case, 1, "scotch", None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            decomposition_preview(case, 4, "metis", None),
            EXIT_INVALID_INVOCATION
        );
    }

    /// NUM-16: the force direction parses (axis letters or three numbers) and an invalid one,
    /// or an unknown method, exits 2 before any file is read.
    /// INT-09: `orion export-mesh` refuses an unknown format and an existing file (exit 2) and a
    /// folder with no mesh (exit 1, naming the fix).
    #[test]
    fn test_int_09_export_mesh_arguments_and_exit_codes() {
        let missing = std::path::Path::new("definitely-not-a-case-folder");
        let out = std::env::temp_dir().join(format!("orion-int09-{}.msh", std::process::id()));
        std::fs::remove_file(&out).ok();
        assert_eq!(
            export_mesh(missing, "fluent", &out, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            export_mesh(missing, "gmsh", &out, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            export_mesh(missing, "cgns", &out, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_file(&out).ok();
        std::fs::write(&out, "x").unwrap();
        assert_eq!(
            export_mesh(missing, "gmsh", &out, None),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_file(&out).ok();
        let cli = Cli::try_parse_from(["orion", "export-mesh", "case", "--out", "a.msh"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::ExportMesh { ref format, .. }) if format == "gmsh")
        );
    }

    /// NUM-18: `orion periodicity-check` refuses a bad density or tolerance (exit 2), a folder
    /// with no result exits 1 with the next action, and the arguments parse.
    #[test]
    fn test_num_18_periodicity_check_arguments_and_exit_codes() {
        let missing = std::path::Path::new("definitely-not-a-case-folder");
        assert_eq!(
            periodicity_check(missing, 0.5, 0.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            periodicity_check(missing, -1.0, 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            periodicity_check(missing, 0.5, 1.0),
            EXIT_OPERATIONAL_FAILURE
        );
        let cli = Cli::try_parse_from(["orion", "periodicity-check", "case", "--tolerance", "1"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::PeriodicityCheck { tolerance, .. }) if tolerance == 1.0
        ));
    }

    /// NUM-18: `orion symmetry-check` refuses an invalid normal, point, density or tolerance
    /// with exit 2 before reading the case; a case without results exits 1 naming the next action.
    #[test]
    fn test_num_18_symmetry_check_arguments_and_exit_codes() {
        let missing = std::path::Path::new("no-such-case");
        assert_eq!(
            symmetry_check(missing, "up", None, 0.5, &[], 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", Some("1,2"), 0.5, &[], 1.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", None, 0.5, &[], 0.0),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            symmetry_check(missing, "y", Some("0,0,0"), 0.5, &[], 1.0),
            EXIT_OPERATIONAL_FAILURE
        );
        let cli =
            Cli::try_parse_from(["orion", "symmetry-check", "case", "--patches", "a,b"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::SymmetryCheck { ref patches, tolerance, .. })
                if patches == &["a", "b"] && tolerance == 0.5
        ));
    }

    #[test]
    fn test_num_16_force_direction_and_method_arguments() {
        assert_eq!(parse_force_direction("x"), Ok([1.0, 0.0, 0.0]));
        assert_eq!(parse_force_direction(" Z "), Ok([0.0, 0.0, 1.0]));
        assert_eq!(parse_force_direction("1, 0.5,0"), Ok([1.0, 0.5, 0.0]));
        for bad in ["", "w", "1,2", "0,0,0", "1,2,x"] {
            assert!(parse_force_direction(bad).is_err(), "{bad}");
        }
        let missing = std::path::Path::new("no-such-case");
        assert_eq!(
            flow_balance(missing, 1.0, false, None, None, Some(("up", "surface"))),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            flow_balance(missing, 1.0, false, None, None, Some(("x", "magic"))),
            EXIT_INVALID_INVOCATION
        );
    }

    #[test]
    fn test_msh_20_shock_check_exit_codes() {
        let missing = std::env::temp_dir().join("orion-shock-check-missing-case");
        assert_eq!(
            shock_check(&missing, 6.0, 0.1, "cone"),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            shock_check(&missing, 6.0, 0.1, "cylinder"),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            shock_check(&missing, 0.8, 0.1, "sphere"),
            EXIT_OPERATIONAL_FAILURE
        );
    }

    /// NUM-06: `orion time-step-study` parses its options and refuses invalid inputs with exit
    /// 2 before anything is copied or run.
    #[test]
    fn test_num_06_time_step_study_command_refuses_invalid_inputs() {
        let root = std::env::temp_dir().join(format!("orion-num06-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let case = root.join("case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(
            case.join("system/controlDict"),
            "startTime       0;\nendTime         1;\ndeltaT          0.1;\n",
        )
        .unwrap();
        std::fs::write(
            case.join("system/fvSchemes"),
            "ddtSchemes\n{\n    default         Euler;\n}\n",
        )
        .unwrap();
        let cli = Cli::try_parse_from([
            "orion",
            "time-step-study",
            case.to_str().unwrap(),
            "--dt",
            "0.05",
            "--probe-field",
            "U",
            "--component",
            "x",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::TimeStepStudy { ratio, probe: 0, .. }) if ratio == 2.0
        ));
        let run = |dt: f64, field: Option<&str>, component: Option<&str>, coef: Option<&str>| {
            time_step_study(
                &case,
                dt,
                2.0,
                field,
                0,
                component,
                coef,
                Some("none:v2406"),
            )
        };
        // No quantity, an unknown coefficient or component, a step off the end time.
        assert_eq!(run(0.05, None, None, None), EXIT_INVALID_INVOCATION);
        assert_eq!(run(0.05, None, None, Some("cx")), EXIT_INVALID_INVOCATION);
        assert_eq!(
            run(0.05, Some("U"), Some("w"), None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(run(0.03, Some("T"), None, None), EXIT_INVALID_INVOCATION);
        assert_eq!(run(-1.0, Some("T"), None, None), EXIT_INVALID_INVOCATION);
        // Nothing was copied for a refused study.
        assert!(!root.join("time-step-study-1").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// PHY-08: `orion forward-step-case` writes the case with the gas entered, a bad gas exits
    /// 1 and an unknown limiter exits 2.
    #[test]
    fn test_phy_08_forward_step_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-fwdstep-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let args = |extra: &[&str]| {
            let mut argv = vec!["orion", "forward-step-case", dir.to_str().unwrap()];
            argv.extend_from_slice(extra);
            match Cli::try_parse_from(argv).unwrap().command {
                Some(Command::ForwardStepCase(a)) => a,
                other => panic!("{other:?}"),
            }
        };
        let ok = args(&["--cp", "1005", "--mu", "0", "--flux", "tadmor"]);
        assert_eq!(forward_step_case(&ok), EXIT_SUCCESS);
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("Cp          1005;"));
        assert!(thermo.contains("transport       const;"));
        let _ = std::fs::remove_dir_all(&dir);
        // ADV-03 / ADV-09: a shared gas preset, and a subsonic case gets the non-reflecting
        // outlet on its own.
        let sub = args(&["--gas", "air-sutherland-fitted", "--mach", "0.5"]);
        assert_eq!(forward_step_case(&sub), EXIT_SUCCESS);
        let p = std::fs::read_to_string(dir.join("0/p")).unwrap();
        assert!(p.contains("type waveTransmissive; field p;"), "{p}");
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("As          1.54716e-6;"), "{thermo}");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            forward_step_case(&args(&["--gas", "air-polynomial"])),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            forward_step_case(&args(&["--outlet", "sideways"])),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            forward_step_case(&args(&["--cp", "100"])),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!dir.exists());
        assert_eq!(
            forward_step_case(&args(&["--limiter", "superbee"])),
            EXIT_INVALID_INVOCATION
        );
    }

    /// ADV-12: `orion transonic-airfoil` writes either solver's case, reports a missing run as
    /// 1 and an unknown solver as 2.
    #[test]
    fn test_adv_12_transonic_airfoil_command() {
        let dir = std::env::temp_dir().join(format!("orion-transonic-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            transonic_airfoil(
                &dir,
                "pressure-based",
                false,
                &TransonicOverrides::default()
            ),
            EXIT_SUCCESS
        );
        let control = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(control.contains("application     rhoPimpleFoam;"));
        assert_eq!(
            transonic_airfoil(&dir, "pressure-based", true, &TransonicOverrides::default()),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            transonic_airfoil(&dir, "implicit", false, &TransonicOverrides::default()),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-04: `orion hypersonic-plate` writes the case, reports a missing run as 1 and an
    /// invalid Mach number as 1 with the fix on stderr.
    #[test]
    fn test_adv_04_hypersonic_plate_command() {
        use case_writer::hypersonic_plate::HypersonicPlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-hyperplate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = HypersonicPlateSpec::default();
        assert_eq!(hypersonic_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(
            hypersonic_plate(&dir, &spec, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = HypersonicPlateSpec { mach: 1.0, ..spec };
        assert_eq!(
            hypersonic_plate(&dir, &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-06: `orion wedge-shock` writes the case, reports a missing run as 1 and an
    /// unattached shock as 1.
    #[test]
    fn test_adv_06_wedge_shock_command() {
        use meshing::wedge_shock::WedgeSpec;
        let dir = std::env::temp_dir().join(format!("orion-wedge-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = WedgeSpec::default();
        assert_eq!(wedge_shock(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(wedge_shock(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = WedgeSpec {
            theta_deg: 45.0,
            ..spec
        };
        assert_eq!(wedge_shock(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-23 / ADV-18: `orion rotor-sweep` refuses a base case without a rotating zone, makes
    /// the cases from one that has it, and `orion rotor-performance` reports a missing forces
    /// output as 1.
    #[test]
    fn test_adv_23_rotor_sweep_command() {
        use run_control::rotor_sweep::{RotorSweep, SweepKind};
        let root = std::env::temp_dir().join(format!("orion-rotor-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let base = root.join("base");
        std::fs::create_dir_all(base.join("constant")).unwrap();
        let sweep = RotorSweep {
            kind: SweepKind::RotationRate,
            values: vec![500.0, 1000.0],
            radius_m: 0.1,
            fixed: 0.0,
        };
        let no_patches: Vec<String> = Vec::new();
        fn args<'a>(
            base: &'a std::path::Path,
            out: &'a std::path::Path,
            sweep: &RotorSweep,
            report: bool,
            patches: &'a [String],
        ) -> RotorSweepArgs<'a> {
            RotorSweepArgs {
                base,
                out,
                sweep: sweep.clone(),
                report,
                patches,
                axis: [0.0, 0.0, 1.0],
                origin: [0.0; 3],
                density: 1.2,
            }
        }
        let out = root.join("cases");
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, false, &no_patches)),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::write(
            base.join("constant/MRFProperties"),
            "MRF1\n{\n    omega     1;\n}\n",
        )
        .unwrap();
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, false, &no_patches)),
            EXIT_SUCCESS
        );
        assert!(out.join("case-0002/constant/MRFProperties").exists());
        assert_eq!(
            rotor_sweep(&args(&base, &out, &sweep, true, &no_patches)),
            EXIT_INVALID_INVOCATION
        );
        let rotor = post_processing::rotor_performance::RotorSetup {
            radius_m: 0.1,
            omega_rad_s: 10.0,
            axis: [0.0, 0.0, 1.0],
            axial_speed_m_s: 0.0,
            density_kg_m3: 1.2,
        };
        assert_eq!(
            rotor_performance(&out.join("case-0001"), &["blade".into()], [0.0; 3], &rotor),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&root).ok();
    }

    /// ADV-24: `orion fan-curve` reports a case with no result as 1 and a reference file that is
    /// not numbers as 2.
    #[test]
    fn test_adv_24_fan_curve_command_errors() {
        let dir = std::env::temp_dir().join(format!("orion-fan-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("case")).unwrap();
        let cases = [dir.join("case")];
        assert_eq!(
            fan_curve(&cases, "inlet", "outlet", 1.2, None, &dir),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = dir.join("ref.csv");
        std::fs::write(&bad, "flow,rise\n1,2\n3,x\n").unwrap();
        assert_eq!(
            fan_curve(
                &cases,
                "inlet",
                "outlet",
                1.2,
                Some(bad.to_str().unwrap()),
                &dir
            ),
            EXIT_INVALID_INVOCATION
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-21: `orion multi-rotor` writes a two-rotor case, refuses a rotor with no rate, and
    /// reports a missing run as 1.
    #[test]
    fn test_adv_21_multi_rotor_command() {
        use meshing::multi_rotor::MultiRotorSpec;
        let dir = std::env::temp_dir().join(format!("orion-multi-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = MultiRotorSpec::default();
        assert_eq!(multi_rotor(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("constant/MRFProperties").exists());
        assert_eq!(multi_rotor(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let mut bad = MultiRotorSpec::default();
        bad.rotors[0].rpm = 0.0;
        let other = dir.join("bad");
        assert_eq!(multi_rotor(&other, &bad, false), EXIT_OPERATIONAL_FAILURE);
        assert!(!other.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-01: `orion blunt-body` writes the case in both gases, and reports a missing run and an
    /// invalid Mach number as 1.
    #[test]
    fn test_adv_01_blunt_body_command() {
        use meshing::blunt_body::{BluntGas, BluntSpec};
        let dir = std::env::temp_dir().join(format!("orion-blunt-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = BluntSpec::default();
        assert_eq!(blunt_body(&dir, &spec, false, None, None), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(
            blunt_body(&dir, &spec, true, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        let real = BluntSpec {
            gas: BluntGas::VariableCp,
            ..BluntSpec::default()
        };
        assert_eq!(blunt_body(&dir, &real, false, None, None), EXIT_SUCCESS);
        let thermo =
            std::fs::read_to_string(dir.join("constant/thermophysicalProperties")).unwrap();
        assert!(thermo.contains("janaf"));
        let bad = BluntSpec {
            mach: 2.0,
            ..BluntSpec::default()
        };
        assert_eq!(
            blunt_body(&dir, &bad, false, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-07: `--shock-fit-from` refuses an unsolved case and `--compare` a case that was not
    /// fitted, both with 1.
    #[test]
    fn test_adv_07_shock_fit_refusals() {
        use meshing::blunt_body::BluntSpec;
        let base = std::env::temp_dir().join(format!("orion-shockfit-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let (solved, fitted) = (base.join("solved"), base.join("fitted"));
        let spec = BluntSpec::default();
        assert_eq!(blunt_body(&solved, &spec, false, None, None), EXIT_SUCCESS);
        assert_eq!(
            blunt_body(&fitted, &spec, false, Some(&solved), None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!fitted.join("system/blockMeshDict").exists());
        assert_eq!(
            blunt_body(&solved, &spec, true, None, Some(&solved)),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-31 and ADV-28: `orion pulsating-sphere` and `orion fsi-flap` write their cases and
    /// report a missing run as 1.
    #[test]
    fn test_adv_31_adv_28_commands() {
        let base = std::env::temp_dir().join(format!("orion-adv31-28-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let sphere = base.join("sphere");
        let spec = meshing::pulsating_sphere::PulsatingSpec::default();
        assert_eq!(pulsating_sphere(&sphere, &spec, false), EXIT_SUCCESS);
        assert!(sphere.join("system/blockMeshDict").exists());
        assert_eq!(
            pulsating_sphere(&sphere, &spec, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let flap = base.join("flap");
        let spec = meshing::fsi_flap::FlapSpec::default();
        assert_eq!(fsi_flap(&flap, &spec, false), EXIT_SUCCESS);
        assert!(flap.join("precice-config.xml").exists());
        assert_eq!(fsi_flap(&flap, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = meshing::fsi_flap::FlapSpec {
            end_time_s: 0.0,
            ..spec
        };
        assert_eq!(
            fsi_flap(&base.join("bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-26: `orion store-separation` writes the settling stage, refuses to release an unmeshed
    /// case and to report a missing run, and refuses a release time that is not published.
    #[test]
    fn test_adv_26_store_separation_command() {
        use meshing::store_separation::StoreSpec;
        let dir = std::env::temp_dir().join(format!("orion-store-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = StoreSpec::default();
        assert_eq!(store_separation(&dir, &spec, false, false), EXIT_SUCCESS);
        assert!(dir.join("constant/triSurface/storeFins.stl").exists());
        assert!(dir.join("system/snappyHexMeshDict").exists());
        assert_eq!(
            store_separation(&dir, &spec, true, false),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            store_separation(&dir, &spec, false, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = StoreSpec {
            start_time_s: 0.055,
            ..spec
        };
        assert_eq!(
            store_separation(&dir.join("bad"), &bad, false, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-14: `orion flat-plate` writes the case, reports a missing run as 1 and a turbulence
    /// level out of range as 1.
    #[test]
    fn test_adv_14_flat_plate_command() {
        use meshing::flat_plate_transition::PlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-plate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = PlateSpec::default();
        assert_eq!(flat_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(flat_plate(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = PlateSpec {
            tu_percent: 40.0,
            ..spec
        };
        assert_eq!(flat_plate(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-19: `orion actuator-disk` writes the case, reports a missing run as 1 and a thrust
    /// coefficient of 1 or more as 1.
    #[test]
    fn test_adv_19_actuator_disk_command() {
        use meshing::actuator_disk::DiskSpec;
        let dir = std::env::temp_dir().join(format!("orion-disk-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = DiskSpec::default();
        assert_eq!(actuator_disk(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("constant/fvOptions").exists());
        assert_eq!(actuator_disk(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = DiskSpec {
            thrust_coefficient: 1.0,
            ..spec
        };
        assert_eq!(actuator_disk(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-18, ADV-19, ADV-10: the three new case commands write their cases, name a missing run
    /// as exit 1, and reject bad inputs.
    #[test]
    fn test_adv_18_19_10_case_commands() {
        let base = std::env::temp_dir().join(format!("orion-adv-new-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        let hover = base.join("hover");
        let spec = meshing::hover_rotor::HoverSpec::default();
        assert_eq!(hover_rotor(&hover, &spec, false), EXIT_SUCCESS);
        assert!(hover.join("constant/triSurface/blade1.stl").exists());
        assert_eq!(hover_rotor(&hover, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = meshing::hover_rotor::HoverSpec {
            rpm: 4000.0,
            ..spec
        };
        assert_eq!(
            hover_rotor(&base.join("hover-bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        let line = base.join("line");
        let lspec = meshing::actuator_line::LineSpec::default();
        assert_eq!(actuator_line(&line, &lspec, false), EXIT_SUCCESS);
        assert!(line.join("constant/fvOptions").exists());
        assert_eq!(actuator_line(&line, &lspec, true), EXIT_OPERATIONAL_FAILURE);
        let ramp = base.join("ramp");
        let rspec = meshing::ramp_inlet::RampSpec::default();
        assert_eq!(ramp_inlet(&ramp, &rspec, false), EXIT_SUCCESS);
        assert!(ramp.join("system/blockMeshDict").exists());
        assert_eq!(ramp_inlet(&ramp, &rspec, true), EXIT_OPERATIONAL_FAILURE);
        // The analysis tool names a bad axis and a bad range, and a missing solved case.
        let free = (101_325.0, 300.0, 3.0);
        assert_eq!(
            inlet_analysis(&ramp, "w", 0.1, "y", "0,1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            inlet_analysis(&ramp, "x", 0.1, "y", "0;1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            inlet_analysis(&ramp, "x", 0.1, "y", "0,1", free, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&base).ok();
    }

    /// ADV-25: `orion falling-sphere` writes the case, reports a missing run as 1 and a sphere
    /// lighter than air as 1.
    #[test]
    fn test_adv_25_falling_sphere_command() {
        use meshing::falling_sphere::SphereSpec;
        let dir = std::env::temp_dir().join(format!("orion-sphere-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = SphereSpec::default();
        assert_eq!(falling_sphere(&dir, &spec, false, None), EXIT_SUCCESS);
        assert!(dir.join("constant/dynamicMeshDict").exists());
        assert_eq!(
            falling_sphere(&dir, &spec, true, None),
            EXIT_OPERATIONAL_FAILURE
        );
        let bad = SphereSpec {
            sphere_density_kg_m3: 1.0,
            ..spec
        };
        assert_eq!(
            falling_sphere(&dir, &bad, false, None),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-11: `orion nozzle-case` writes the case, reports a missing run as 1 and a pressure
    /// ratio that puts a shock in the nozzle as 1.
    #[test]
    fn test_adv_11_nozzle_case_command() {
        use meshing::nozzle_thrust::NozzleSpec;
        let dir = std::env::temp_dir().join(format!("orion-nozzle-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = NozzleSpec::default();
        assert_eq!(nozzle_case(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").exists());
        assert_eq!(nozzle_case(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = NozzleSpec {
            pressure_ratio: 1.5,
            ..spec
        };
        assert_eq!(nozzle_case(&dir, &bad, false), EXIT_OPERATIONAL_FAILURE);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-09: `orion pulse-case` writes the case, reports a missing run as 1 and an unknown
    /// outlet as 2.
    #[test]
    fn test_adv_09_pulse_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-pulse-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pulse_case(&dir, "non-reflecting", 1.0, false), EXIT_SUCCESS);
        assert!(dir.join("0/p").exists());
        assert_eq!(
            pulse_case(&dir, "non-reflecting", 1.0, true),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            pulse_case(&dir, "open", 1.0, false),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            pulse_case(&dir, "non-reflecting", -1.0, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-30: `orion porous-case` writes the case, refuses a 1-cell zone and reports a missing
    /// run as 1.
    #[test]
    fn test_adv_30_porous_case_command() {
        let dir = std::env::temp_dir().join(format!("orion-porous-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            porous_case(&dir, 1e6, 100.0, 0.2, None, 1.0, false),
            EXIT_SUCCESS
        );
        assert!(dir.join("system/fvOptions").exists());
        assert_eq!(
            porous_case(&dir, 1e6, 100.0, 0.2, None, 1.0, true),
            EXIT_OPERATIONAL_FAILURE
        );
        let thin = dir.join("thin");
        assert_eq!(
            porous_case(&thin, 0.0, 0.0, 0.005, Some(2.0), 3.0, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-17: `orion abl-case` writes the case and refuses a zero roughness.
    #[test]
    fn test_adv_17_abl_case_command() {
        use case_writer::abl::AblSpec;
        let dir = std::env::temp_dir().join(format!("orion-abl-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(abl_case(&dir, AblSpec::default()), EXIT_SUCCESS);
        assert!(dir.join("0/U").exists());
        let bad = dir.join("bad");
        let zero = AblSpec {
            z0_m: 0.0,
            ..AblSpec::default()
        };
        assert_eq!(abl_case(&bad, zero), EXIT_OPERATIONAL_FAILURE);
        assert!(!bad.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-29: `orion heated-plate` writes the case, refuses a zero conductivity and reports a
    /// missing run as 1.
    #[test]
    fn test_adv_29_heated_plate_command() {
        use case_writer::heated_plate::HeatedPlateSpec;
        let dir = std::env::temp_dir().join(format!("orion-plate-cli-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let spec = HeatedPlateSpec::default();
        assert_eq!(heated_plate(&dir, &spec, false), EXIT_SUCCESS);
        assert!(dir.join("0/solid/T").exists());
        assert_eq!(heated_plate(&dir, &spec, true), EXIT_OPERATIONAL_FAILURE);
        let bad = HeatedPlateSpec {
            solid_conductivity: 0.0,
            ..spec
        };
        assert_eq!(
            heated_plate(&dir.join("bad"), &bad, false),
            EXIT_OPERATIONAL_FAILURE
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// ADV-40: `orion venturi-case` writes the case, and a throat wider than the inlet exits 1
    /// and writes nothing.
    #[test]
    fn test_adv_40_venturi_case_command_writes_the_case_and_refuses_bad_input() {
        use case_writer::venturi::VenturiSpec;
        let dir = std::env::temp_dir().join(format!("orion-venturi-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(venturi_case(&dir, &VenturiSpec::default()), EXIT_SUCCESS);
        assert!(dir.join("system/blockMeshDict").is_file());
        let bad =
            std::env::temp_dir().join(format!("orion-venturi-cli-bad-{}", std::process::id()));
        let wide = VenturiSpec {
            throat_diameter_m: 0.08,
            ..VenturiSpec::default()
        };
        assert_eq!(venturi_case(&bad, &wide), EXIT_OPERATIONAL_FAILURE);
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FAA-11: `orion ice-shape` on a case that has no droplet hits exits 1, names the next
    /// step and writes nothing; the command parses with its defaults.
    #[test]
    fn test_faa_11_ice_shape_command_names_the_problem_and_parses() {
        let dir = std::env::temp_dir().join(format!("orion-ice-cli-{}", std::process::id()));
        let out = dir.join("out");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            ice_shape(&dir, "wing", 880.0, &out),
            EXIT_OPERATIONAL_FAILURE
        );
        assert!(!out.exists());
        let parsed = Cli::try_parse_from([
            "orion",
            "ice-shape",
            "case",
            "--patch",
            "wing",
            "--out",
            "o",
        ])
        .expect("parses");
        assert!(matches!(
            parsed.command,
            Some(Command::IceShape { ice_density, .. }) if ice_density == 880.0
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-37: `orion flow-balance` on a folder with no result exits 1 and a bad density exits 2.
    #[test]
    fn test_adv_37_flow_balance_command_names_the_problem() {
        let dir = std::env::temp_dir().join(format!("orion-flow-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            flow_balance(&dir, 1000.0, false, None, None, None),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            flow_balance(&dir, 0.0, false, None, None, None),
            EXIT_INVALID_INVOCATION
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADV-36: `orion pipe-case` writes the wedge case for water at Reynolds number 1000 and
    /// refuses a pipe with no diameter (exit 1) and an unknown fluid (exit 2), writing nothing.
    #[test]
    fn test_adv_36_pipe_case_command_writes_the_case_and_refuses_bad_input() {
        let dir = std::env::temp_dir().join(format!("orion-pipe-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Re 1000 for water in a 50 mm pipe: U = Re mu / (rho D), Q = U A.
        let q = 1000.0 * 1.002e-3 / (998.2 * 0.05) * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        let ok = pipe_case(
            &dir,
            0.05,
            5.0,
            Some(q),
            None,
            Some("water"),
            None,
            None,
            0.0,
            None,
            false,
            Some(0.5),
        );
        assert_eq!(ok, EXIT_SUCCESS);
        // ADV-35: the scalar's field, scheme, solver and function object are in the case, and a
        // case that has not been solved has no balance (exit 1).
        assert!(dir.join("0/tracer").is_file());
        assert!(std::fs::read_to_string(dir.join("system/fvSchemes"))
            .unwrap()
            .contains("div(phi,tracer)"));
        assert!(std::fs::read_to_string(dir.join("system/controlDict"))
            .unwrap()
            .contains("scalarTransport"));
        assert_eq!(scalar_balance(&dir, "tracer"), EXIT_OPERATIONAL_FAILURE);
        // A power-law fluid (ADV-38) at a laminar flow rate.
        let pl = std::env::temp_dir().join(format!("orion-pipe-cli-pl-{}", std::process::id()));
        let q_pl = 0.15 * std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        let code = pipe_case(
            &pl,
            0.05,
            3.0,
            Some(q_pl),
            None,
            None,
            Some(1000.0),
            None,
            0.0,
            Some((0.5, 0.6)),
            false,
            None,
        );
        assert_eq!(code, EXIT_SUCCESS);
        let transport = std::fs::read_to_string(pl.join("constant/transportProperties")).unwrap();
        assert!(transport.contains("powerLaw"));
        let _ = std::fs::remove_dir_all(&pl);
        assert!(dir.join("system/blockMeshDict").is_file());
        assert!(dir.join("0/U").is_file());
        let bad = std::env::temp_dir().join(format!("orion-pipe-cli-bad-{}", std::process::id()));
        assert_eq!(
            pipe_case(
                &bad,
                0.0,
                5.0,
                Some(q),
                None,
                None,
                None,
                None,
                0.0,
                None,
                false,
                None
            ),
            EXIT_OPERATIONAL_FAILURE
        );
        assert_eq!(
            pipe_case(
                &bad,
                0.05,
                5.0,
                Some(q),
                None,
                Some("oil"),
                None,
                None,
                0.0,
                None,
                false,
                None
            ),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            pipe_case(&bad, 0.05, 5.0, None, None, None, None, None, 0.0, None, false, None),
            EXIT_INVALID_INVOCATION
        );
        assert!(!bad.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    /// NUM-08 / NUM-10: `compare-study` parses, and refuses an unknown setting, length unit or
    /// setup file with exit 2 before making or running anything.
    #[test]
    fn test_num_08_compare_study_parses_and_refuses_bad_input() {
        let cli = Cli::try_parse_from([
            "orion",
            "compare-study",
            "c",
            "--setup",
            "s.toml",
            "--vary",
            "schemes",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::CompareStudy { parallel: 1, .. })
        ));
        let none = std::path::Path::new("none");
        assert_eq!(
            compare_study(none, none, "mesh", "m", 1, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            compare_study(none, none, "schemes", "yd", 1, None),
            EXIT_INVALID_INVOCATION
        );
        assert_eq!(
            compare_study(none, none, "turbulence", "m", 1, None),
            EXIT_INVALID_INVOCATION
        );
    }
    use clap::Parser;

    /// `run-script sweep.toml` (relative to the current folder) still hands the backend full
    /// case paths — the real WSL2 bridge refuses a relative one.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_variants_dir_is_absolute_for_a_relative_sweep_path() {
        let dir = variants_dir_for(std::path::Path::new("sweep.toml"), "sweep").unwrap();
        assert!(dir.is_absolute(), "{}", dir.display());
        assert_eq!(dir, std::env::current_dir().unwrap().join("sweep-variants"));
        assert!(
            !dir.to_string_lossy().starts_with(r"\?\"),
            "{}",
            dir.display()
        );

        let nested = variants_dir_for(std::path::Path::new(r"studies\wing.toml"), "wing").unwrap();
        assert_eq!(
            nested,
            std::env::current_dir()
                .unwrap()
                .join("studies")
                .join("wing-variants")
        );
    }

    /// TOR-01-3Vko3rn: an invalid command line names what is wrong, then the usage hint
    /// TOR-01-WdZJz4m's scenario checks for.
    #[test]
    fn test_invalid_invocation_names_the_problem() {
        let message = |args: &[&str]| {
            let err = Cli::try_parse_from(args).expect_err("invalid");
            invalid_invocation_message(&err)
        };
        assert_eq!(
            message(&["orion", "--bogus"]),
            "Error: unknown option '--bogus'.\nTry 'orion --help' for usage."
        );
        let missing = message(&["orion", "run-script"]);
        assert!(
            missing.starts_with("Error: missing required argument"),
            "{missing}"
        );
        assert!(missing.contains("<FILE>"), "{missing}");
        let unknown = message(&["orion", "frobnicate"]);
        assert!(
            unknown.starts_with("Error: unknown command 'frobnicate'"),
            "{unknown}"
        );
    }

    /// An app-written case with no mesh yet (blockMeshDict + snappyHexMeshDict).
    fn unmeshed_case(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "orion-headless-gate-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        for file in ["blockMeshDict", "snappyHexMeshDict"] {
            std::fs::write(dir.join("system").join(file), "// dictionary\n").unwrap();
        }
        std::fs::write(dir.join("system/controlDict"), "endTime 10;\n").unwrap();
        // `write_case` always writes the geometry; here no face is named (unnamed region only).
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid geometry\nendsolid geometry\n",
        )
        .unwrap();
        dir
    }

    /// TOR-02-EioUsOx / TOR-02-JUj2d4X (issue #55): a headless mesh where a named patch ended up
    /// with 0 faces fails the case with the Named patches problem, as the Mesh Workspace does.
    #[test]
    fn test_tor_02_eiousox_headless_mesh_fails_a_zero_face_named_patch() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("named-patches");
        // Written by the app: its blockMeshDict carries the SI marker.
        std::fs::write(
            dir.join("system/blockMeshDict"),
            format!("{}\n", meshing::case_writer::SI_LENGTHS_MARKER),
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\n",
        )
        .unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check 'Named patches' (see mesh.log): "),
            "{why}"
        );
        assert!(
            why.contains(&meshing::patch_faces::zero_faces_problem("wing")),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-JUj2d4X: when other checks fail too, the headless error names the Named patches
    /// failure (which no override can clear) rather than the first failed checkMesh check.
    #[test]
    fn test_tor_02_juj2d4x_headless_names_the_non_overridable_failure_first() {
        let dir = unmeshed_case("named-patches-first");
        std::fs::write(
            dir.join("system/blockMeshDict"),
            format!("{}\n", meshing::case_writer::SI_LENGTHS_MARKER),
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\n",
        )
        .unwrap();
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check 'Named patches' (see mesh.log): "),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #86 review: a prepared motorBike-style snappy case (its own `.obj`, no
    /// `geometry.stl`) meshes and passes the gate headless — nothing is named on S-01, so no
    /// Named patches check applies, as in the GUI.
    #[test]
    fn test_tor_04_mvwryn1_prepared_snappy_case_without_geometry_stl_passes() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("motorbike");
        std::fs::remove_file(dir.join("constant/triSurface/geometry.stl")).unwrap();
        std::fs::write(
            dir.join("constant/triSurface/motorBike.obj"),
            "o motorBike\n",
        )
        .unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log =
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).expect("passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stop flag that is never set: the case runs to its end.
    fn no_stop() -> std::sync::atomic::AtomicBool {
        std::sync::atomic::AtomicBool::new(false)
    }

    /// Issue #92: a set stop flag (timeout or Ctrl+C) stops headless meshing — its process is
    /// cancelled, its log kept — and the case fails without its quality gate.
    #[test]
    fn test_issue_92_stopped_headless_mesh_fails_and_keeps_its_log() {
        for snappy in [true, false] {
            let dir = unmeshed_case(&format!("stopped-{snappy}"));
            if !snappy {
                std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
            }
            let mut backend = stub_backend::StubBackend::new().with_keeps_running();
            let running = backend.running_flag();
            let stop = std::sync::atomic::AtomicBool::new(true);
            let why = headless_mesh(&dir, &v11(), &mut backend, 64, &stop).unwrap_err();
            assert_eq!(why, "meshing was stopped (see mesh.log)");
            assert!(dir.join("mesh.log").is_file());
            assert!(
                !running.load(std::sync::atomic::Ordering::SeqCst),
                "process stopped"
            );
            assert!(
                !backend
                    .programs_started
                    .iter()
                    .any(|(p, _)| p == "checkMesh"),
                "{:?}",
                backend.programs_started
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// TOR-04-dOtQK8Z: every case that ran to completion (converged or not) leaves no error
    /// (exit 0); a case that failed, timed out or was cancelled gives an error naming how many
    /// and the next action (exit 1).
    #[test]
    fn test_tor_04_dotqk8z_unfinished_cases_message_per_outcome() {
        use run_control::sweep::{CaseOutcome, CaseStop};
        let case = |stopped: Option<CaseStop>, failed: bool, converged: bool| CaseOutcome {
            index: 0,
            dir: std::path::PathBuf::from(r"C:\s\case-0001"),
            failed,
            converged,
            started_at: std::time::SystemTime::now(),
            failure: None,
            log_path: None,
            mesh_log_path: None,
            stopped,
            inputs: None,
        };
        // Ran to completion, 2 of 3 not converged: no error.
        assert_eq!(
            unfinished_cases_message(&[
                case(None, false, false),
                case(None, false, true),
                case(None, false, false)
            ]),
            None
        );
        // One failed case (mesh gate, solver crash, refused start).
        assert_eq!(
            unfinished_cases_message(&[case(None, true, false), case(None, false, false)])
                .as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 failed. Each one's \
                 line above names the cause; fix the failed cases (their mesh.log and run.log \
                 are in each case folder), then run the sweep again."
            )
        );
        // One timed out.
        assert_eq!(
            unfinished_cases_message(&[case(Some(CaseStop::TimedOut), true, false)]).as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 timed out. Each one's \
                 line above names the cause; check the timed-out cases or raise \
                 case_timeout_minutes in the sweep file, then run the sweep again."
            )
        );
        // One cancelled.
        assert_eq!(
            unfinished_cases_message(&[case(Some(CaseStop::Cancelled), true, false)]).as_deref(),
            Some(
                "Error: the sweep did not run every case to completion: 1 cancelled by Ctrl+C. \
                 Each one's line above names the cause; run the sweep again to finish them."
            )
        );
        // A mix.
        let message = unfinished_cases_message(&[
            case(Some(CaseStop::TimedOut), true, false),
            case(Some(CaseStop::TimedOut), true, false),
            case(None, false, false),
            case(None, true, false),
            case(Some(CaseStop::Cancelled), true, false),
            case(Some(CaseStop::NotStarted), true, false),
        ])
        .expect("unfinished cases");
        assert_eq!(
            message,
            "Error: the sweep did not run every case to completion: 1 failed, 2 timed out, 1 \
             cancelled by Ctrl+C, 1 not started. Each one's line above names the cause; check \
             the timed-out cases or raise case_timeout_minutes in the sweep file, then run the \
             sweep again."
        );
    }

    fn v11() -> wsl2_bridge::OpenFoamInstallation {
        wsl2_bridge::OpenFoamInstallation::new(
            "Ubuntu",
            "/opt/openfoam11",
            wsl2_bridge::OpenFoamVersion::V11,
        )
    }

    /// The stub run of the 6-cell fixture mesh whose checkMesh fails three checks.
    fn failing_checkmesh() -> stub_backend::StubBackend {
        use stub_backend::fixtures;
        let mut files = fixtures::block_row_polymesh_files(6);
        files.push(fixtures::set_file("faceSet", "nonOrthoFaces", &[0]));
        files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        files.push(fixtures::set_file("cellSet", "highAspectRatioCells", &[5]));
        stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_FAIL_3))
            .with_program_files("checkMesh", files)
    }

    /// TOR-04-MVwrYN1 (review fix): an unmeshed headless case is meshed by the shared mesher
    /// (`run_mesh_sequence`: blockMesh … checkMesh, in the resolved installation's
    /// distribution) and must pass the GUI's quality gate; its whole log is `mesh.log`.
    #[test]
    fn test_tor_04_mvwryn1_headless_mesh_uses_the_shared_mesher_and_gate() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("pass");
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log =
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).expect("passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs.first(), Some(&"blockMesh"));
        assert_eq!(programs.last(), Some(&"checkMesh"));
        let text = std::fs::read_to_string(dir.join("mesh.log")).unwrap();
        assert!(text.contains("=== checkMesh ==="), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #93: concurrent cases share the default meshing cores — divided, rounded down, at
    /// least 1 each — so together they never exceed the default.
    #[test]
    fn test_issue_93_mesh_cores_are_divided_between_concurrent_cases() {
        assert_eq!(mesh_cores_per_case(7, 1), 7);
        assert_eq!(mesh_cores_per_case(7, 2), 3);
        assert_eq!(mesh_cores_per_case(7, 3), 2);
        assert_eq!(mesh_cores_per_case(7, 4), 1);
        assert_eq!(mesh_cores_per_case(7, 20), 1);
        assert_eq!(mesh_cores_per_case(1, 1), 1);
        assert_eq!(mesh_cores_per_case(15, 4), 3);
        for default in 1..=64u32 {
            for cases in 1..=64usize {
                let each = mesh_cores_per_case(default, cases);
                assert!(each >= 1);
                if default as usize >= cases {
                    assert!(
                        each as usize * cases <= default as usize,
                        "{default}/{cases}"
                    );
                }
            }
        }
        // The cases that actually run at once: never more than the sweep has.
        assert_eq!(concurrent_cases(4, 20), 4);
        assert_eq!(concurrent_cases(8, 2), 2);
        assert_eq!(concurrent_cases(3, 0), 1);
    }

    /// Issue #93: headless meshing runs snappyHexMesh on the divided count — `-np <cores>` in
    /// parallel, or serially (issue #80) when a case is left with 1 core.
    #[test]
    fn test_issue_93_headless_mesh_uses_the_divided_core_count() {
        use stub_backend::fixtures;
        let default = wsl2_bridge::detected_default_core_count().expect("cores on Windows");
        for concurrent in [1usize, 2, 64] {
            let dir = unmeshed_case(&format!("cores-{concurrent}"));
            let mut backend = stub_backend::StubBackend::new()
                .with_exit_code(0)
                .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
                .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
            headless_mesh(&dir, &v11(), &mut backend, concurrent, &no_stop())
                .expect("passes the gate");
            let each = mesh_cores_per_case(default, concurrent);
            let started = &backend.programs_started;
            if each == 1 {
                let programs: Vec<&str> = started.iter().map(|(p, _)| p.as_str()).collect();
                assert_eq!(
                    programs,
                    ["blockMesh", "snappyHexMesh", "checkMesh"],
                    "{concurrent}"
                );
            } else {
                let (program, args) = &started[2];
                assert_eq!(program, "mpirun");
                assert_eq!(
                    args[..2],
                    ["-np".to_string(), each.to_string()],
                    "{concurrent}"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Issue #94: an unmeshed case with a blockMeshDict and no snappyHexMeshDict (the pitzDaily
    /// tutorial with no `constant/polyMesh`) is meshed with blockMesh and must pass the same
    /// quality gate before its solver runs; snappyHexMesh never starts.
    #[test]
    fn test_tor_04_mvwryn1_block_mesh_only_case_is_meshed_before_solving() {
        use stub_backend::fixtures;
        let dir = unmeshed_case("block-only");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        std::fs::remove_dir_all(dir.join("constant/triSurface")).unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_output("checkMesh", fixtures::lines(fixtures::CHECKMESH_PASS))
            .with_program_files("checkMesh", fixtures::block_row_polymesh_files(6));
        let log = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop())
            .expect("meshed and passes the gate");
        assert_eq!(log, Some(dir.join("mesh.log")));
        let programs: Vec<&str> = backend
            .programs_started
            .iter()
            .map(|(p, _)| p.as_str())
            .collect();
        assert_eq!(programs, ["blockMesh", "checkMesh"]);
        let _ = std::fs::remove_dir_all(&dir);

        // A failed gate still refuses the solve, and names the case's own blockMeshDict as the
        // thing to fix (PR #106 review: the app has no mesh settings for this case).
        let dir = unmeshed_case("block-only-fails");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check '"),
            "{why}"
        );
        assert!(
            why.ends_with("; improve system/blockMeshDict, then run again"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // blockMesh itself failing names system/blockMeshDict too.
        let dir = unmeshed_case("block-only-blockmesh-fails");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        let mut backend = stub_backend::StubBackend::new()
            .with_exit_code(0)
            .with_program_exit_code("blockMesh", 1);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert_eq!(
            why,
            "meshing failed at blockMesh (see mesh.log); fix system/blockMeshDict, then run again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #106 review: an unmeshed case with no system/blockMeshDict (an OpenFOAM 11 tutorial
    /// whose Allrun meshes it from `$FOAM_TUTORIALS/resources/blockMesh/<name>`) fails, naming
    /// where the dictionary goes; nothing runs.
    #[test]
    fn test_tor_04_mvwryn1_unmeshed_case_without_block_mesh_dict_is_refused() {
        let dir = unmeshed_case("no-dicts");
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        std::fs::remove_file(dir.join("system/blockMeshDict")).unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with(
                "the case has no mesh and no system/blockMeshDict to make one; put the case's \
                 blockMeshDict in system/blockMeshDict"
            ),
            "{why}"
        );
        assert!(
            why.contains("$FOAM_TUTORIALS/resources/blockMesh/<name>"),
            "{why}"
        );
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);

        // A case that has a mesh needs no dictionary: it is left as it is.
        let dir = unmeshed_case("meshed-no-dicts");
        std::fs::remove_file(dir.join("system/blockMeshDict")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(dir.join("constant/polyMesh/faces.gz"), "gz").unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        assert_eq!(
            headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()),
            Ok(None)
        );
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// PR #106 review: a case whose only mesh is decomposed (`processor<N>/constant/polyMesh`,
    /// nothing in `constant/polyMesh`) is never re-meshed — meshing would delete the processor
    /// folders and their unreconstructed results. It fails naming the fix, and every processor
    /// folder and result is still there. BlockMesh-only and snappy cases alike.
    #[test]
    fn test_tor_04_mvwryn1_decomposed_mesh_is_not_re_meshed() {
        for (label, snappy) in [("decomposed-block", false), ("decomposed-snappy", true)] {
            let dir = unmeshed_case(label);
            if !snappy {
                std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
            }
            for n in 0..2 {
                let processor = dir.join(format!("processor{n}"));
                std::fs::create_dir_all(processor.join("constant/polyMesh")).unwrap();
                std::fs::write(processor.join("constant/polyMesh/faces"), "faces").unwrap();
                std::fs::create_dir_all(processor.join("100")).unwrap();
                std::fs::write(processor.join("100/U"), "result").unwrap();
            }
            let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
            let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
            assert!(
                why.starts_with(
                    "the case has no mesh in constant/polyMesh but a decomposed one in \
                     processor0, and meshing it would delete the processor folders"
                ),
                "{label}: {why}"
            );
            assert!(why.contains("reconstructParMesh -constant"), "{why}");
            assert!(backend.programs_started.is_empty(), "{label}");
            for n in 0..2 {
                assert!(
                    dir.join(format!("processor{n}/100/U")).is_file(),
                    "{label}: results kept"
                );
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
        // Collated (OpenFOAM 11 `processors<N>`) too.
        let dir = unmeshed_case("decomposed-collated");
        std::fs::create_dir_all(dir.join("processors4/constant/polyMesh")).unwrap();
        std::fs::write(dir.join("processors4/constant/polyMesh/faces"), "faces").unwrap();
        let mut backend = stub_backend::StubBackend::new().with_exit_code(0);
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(why.contains("a decomposed one in processors4"), "{why}");
        assert!(backend.programs_started.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-04-MVwrYN1 (review fix): a mesh that fails the quality gate fails the headless case —
    /// naming the failing check — and its solver never starts.
    #[test]
    fn test_tor_04_mvwryn1_failed_quality_gate_refuses_to_solve() {
        let dir = unmeshed_case("gate-fails");
        let mut backend = failing_checkmesh();
        let why = headless_mesh(&dir, &v11(), &mut backend, 1, &no_stop()).unwrap_err();
        assert!(
            why.starts_with("the mesh failed the quality check '"),
            "{why}"
        );
        assert!(why.contains("see mesh.log"), "{why}");
        assert!(dir.join("mesh.log").is_file());

        let _ = std::fs::remove_dir_all(&dir);

        // Through a sweep: the case fails and no solver starts.
        let dir = unmeshed_case("gate-fails-sweep");
        let observations = std::sync::Arc::new(std::sync::Mutex::new(None));
        let keep = std::sync::Arc::clone(&observations);
        let report = run_control::sweep::run_sweep_with(
            std::slice::from_ref(&dir),
            1,
            &v11(),
            move |_| {
                let backend = failing_checkmesh();
                *keep.lock().unwrap() = Some(backend.observations());
                Box::new(backend) as Box<dyn wsl2_bridge::Backend + Send>
            },
            |_| {},
            std::sync::Arc::new(|c, i, b, s| headless_mesh(c, i, b, 1, s)),
        );
        let case = &report.cases[0];
        assert!(case.failed);
        assert!(
            case.failure
                .as_deref()
                .unwrap_or_default()
                .starts_with("the mesh failed the quality check '"),
            "{:?}",
            case.failure
        );
        let obs = observations.lock().unwrap().clone().unwrap();
        let started: Vec<String> = obs
            .lock()
            .unwrap()
            .iter()
            .map(|o| o.program.clone())
            .collect();
        assert!(
            !started.iter().any(|p| p == "foamRun"),
            "no solver: {started:?}"
        );
        assert_eq!(case.mesh_log_path, Some(dir.join("mesh.log")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
