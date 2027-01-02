// A Windows GUI-subsystem program: double-clicking `orion.exe` opens no console window. A start
// from a terminal still prints there (`console_attach`).
#![cfg_attr(windows, windows_subsystem = "windows")]

use app::cli::{self, Cli, Command, EXIT_SUCCESS};
use app::{gui, logging};

fn main() {
    app::console_attach::attach_parent_console();
    // UIX-41: the language is chosen before any text is shown, the `--help` text included.
    for problem in ui_text::start_from_environment() {
        eprintln!("{problem}");
    }
    let cli: Cli = cli::parse();

    // `orion --headless <script>` (CLAUDE.md "Local Environment") is the same run as
    // `orion run-script <script> --headless`.
    if let Some(script) = &cli.headless {
        logging::init();
        let options = cli::HeadlessOptions {
            openfoam: cli.openfoam.clone(),
            ..cli::HeadlessOptions::default()
        };
        std::process::exit(cli::run_script(script, &options));
    }

    match cli.command {
        Some(Command::SelfCheckLogging) => {
            logging::init();
            tracing::debug!("self-check: debug level");
            tracing::info!("self-check: info level");
            tracing::warn!("self-check: warn level");
            tracing::error!("self-check: error level");
            std::process::exit(EXIT_SUCCESS);
        }
        Some(Command::ExportCase { case, dest }) => {
            logging::init();
            std::process::exit(cli::export_case(&case, &dest));
        }
        Some(Command::RunContainer {
            case,
            image,
            engine,
        }) => {
            logging::init();
            std::process::exit(cli::run_container(&case, &image, &engine));
        }
        Some(Command::RecordActions {
            project_dir,
            name,
            out,
        }) => {
            logging::init();
            std::process::exit(cli::record_actions(&project_dir, &name, &out));
        }
        Some(Command::ReplayActions {
            script,
            project_dir,
            name,
            write_case,
        }) => {
            logging::init();
            std::process::exit(cli::replay_actions(
                &script,
                &project_dir,
                &name,
                write_case.as_deref(),
            ));
        }
        Some(Command::BranchCase { case, out, set }) => {
            logging::init();
            std::process::exit(cli::branch_case(&case, &out, &set));
        }
        Some(Command::ImportEvidence { package, dest }) => {
            logging::init();
            std::process::exit(cli::import_evidence(&package, &dest));
        }
        Some(Command::Rollback { install_dir }) => {
            logging::init();
            std::process::exit(cli::rollback(install_dir.as_deref()));
        }
        Some(Command::VersionDescription { files, out }) => {
            logging::init();
            std::process::exit(cli::version_description(&files, &out));
        }
        Some(Command::LhsDesign {
            vars,
            samples,
            seed,
            out,
        }) => {
            logging::init();
            std::process::exit(cli::lhs_design(&vars, samples, seed, &out));
        }
        Some(Command::PropagateUncertainty { study, coefficient }) => {
            logging::init();
            std::process::exit(cli::propagate_uncertainty(&study, &coefficient));
        }
        Some(Command::Optimize {
            vars,
            evaluator,
            evaluator_args,
            evals,
            tolerance,
            tool,
            tool_args,
            out,
        }) => {
            logging::init();
            std::process::exit(cli::optimize(
                &vars,
                &evaluator,
                &evaluator_args,
                evals,
                tolerance,
                tool.as_deref(),
                &tool_args,
                out.as_deref(),
            ));
        }
        Some(Command::Surrogate {
            study,
            coefficient,
            params,
            at,
            table,
        }) => {
            logging::init();
            std::process::exit(cli::surrogate(
                &study,
                &coefficient,
                &params,
                at.as_deref(),
                table.as_deref(),
            ));
        }
        Some(Command::Note {
            dir,
            name,
            on,
            text,
            add_tags,
            remove_tags,
        }) => {
            logging::init();
            std::process::exit(cli::note(
                &dir,
                &name,
                &on,
                text.as_deref(),
                &add_tags,
                &remove_tags,
            ));
        }
        Some(Command::Search {
            dir,
            text,
            tags,
            solver,
            since,
            until,
            kind,
        }) => {
            logging::init();
            std::process::exit(cli::search(
                &dir,
                &text,
                &tags,
                solver.as_deref(),
                since.as_deref(),
                until.as_deref(),
                kind.as_deref(),
            ));
        }
        Some(Command::MergeStudies { first, second, out }) => {
            logging::init();
            std::process::exit(cli::merge_studies(&first, &second, &out));
        }
        Some(Command::DropletCase { case, conditions }) => {
            logging::init();
            std::process::exit(cli::droplet_case(&case, &conditions));
        }
        Some(Command::ScalarBalance { case, name }) => {
            logging::init();
            std::process::exit(cli::scalar_balance(&case, &name));
        }
        Some(Command::IceShape {
            case,
            patch,
            ice_density,
            out,
        }) => {
            logging::init();
            std::process::exit(cli::ice_shape(&case, &patch, ice_density, &out));
        }
        Some(Command::BendCase {
            case,
            diameter,
            bend_radius,
            inlet_length,
            outlet_length,
            flow_rate,
            fluid,
        }) => {
            logging::init();
            std::process::exit(cli::bend_case(
                &case,
                diameter,
                bend_radius,
                inlet_length,
                outlet_length,
                flow_rate,
                fluid.as_deref(),
            ));
        }
        Some(Command::FlowBalance {
            case,
            density,
            compressible,
            from,
            to,
            force_direction,
            force_method,
        }) => {
            logging::init();
            std::process::exit(cli::flow_balance(
                &case,
                density,
                compressible,
                from.as_deref(),
                to.as_deref(),
                force_direction
                    .as_deref()
                    .map(|direction| (direction, force_method.as_str())),
            ));
        }
        Some(Command::NewCase {
            case,
            template,
            list,
            plugins,
        }) => {
            logging::init();
            std::process::exit(cli::new_case(
                case.as_deref(),
                template.as_deref(),
                list,
                plugins.as_deref(),
            ));
        }
        Some(Command::Plugins { plugins }) => {
            logging::init();
            std::process::exit(cli::plugins(plugins.as_deref()));
        }
        Some(Command::ApplyMeshRecipe {
            case,
            recipe,
            replace,
            plugins,
        }) => {
            logging::init();
            std::process::exit(cli::apply_mesh_recipe(
                &case,
                &recipe,
                replace,
                plugins.as_deref(),
            ));
        }
        Some(Command::PipeCase {
            case,
            diameter,
            length,
            flow_rate,
            pressure_drop,
            fluid,
            density,
            viscosity,
            roughness,
            power_law_consistency,
            power_law_index,
            developed_inlet,
            tracer_core,
        }) => {
            logging::init();
            std::process::exit(cli::pipe_case(
                &case,
                diameter,
                length,
                flow_rate,
                pressure_drop,
                fluid.as_deref(),
                density,
                viscosity,
                roughness,
                power_law_consistency.zip(power_law_index),
                developed_inlet,
                tracer_core,
            ));
        }
        Some(Command::GasProperties {
            model,
            temperatures,
            energy,
            write,
        }) => {
            logging::init();
            std::process::exit(cli::gas_properties(
                &model,
                &temperatures,
                &energy,
                write.as_deref(),
            ));
        }
        Some(Command::TimeStepStudy {
            case,
            dt,
            ratio,
            probe_field,
            probe,
            component,
            coefficient,
            openfoam,
        }) => {
            logging::init();
            std::process::exit(cli::time_step_study(
                &case,
                dt,
                ratio,
                probe_field.as_deref(),
                probe,
                component.as_deref(),
                coefficient.as_deref(),
                openfoam.as_deref(),
            ));
        }
        Some(Command::CompareStudy {
            case,
            setup,
            vary,
            length_unit,
            parallel,
            openfoam,
        }) => {
            logging::init();
            std::process::exit(cli::compare_study(
                &case,
                &setup,
                &vary,
                &length_unit,
                parallel,
                openfoam.as_deref(),
            ));
        }
        Some(Command::Validate {
            case_id,
            all,
            list,
            into,
            openfoam,
        }) => {
            logging::init();
            std::process::exit(cli::validate(
                case_id.as_deref(),
                all,
                list,
                into.as_deref(),
                openfoam.as_deref(),
            ));
        }
        Some(Command::CheckReferences { phase }) => {
            logging::init();
            std::process::exit(cli::check_references(phase.as_deref()));
        }
        Some(Command::SymmetryCheck {
            case,
            normal,
            point,
            tolerance,
            patches,
            density,
        }) => {
            logging::init();
            std::process::exit(cli::symmetry_check(
                &case,
                &normal,
                point.as_deref(),
                tolerance,
                &patches,
                density,
            ));
        }
        Some(Command::ExportMesh {
            case,
            format,
            out,
            results,
            time,
        }) => {
            logging::init();
            let wanted = time.or_else(|| results.then(String::new));
            std::process::exit(cli::export_mesh(&case, &format, &out, wanted.as_deref()));
        }
        Some(Command::ImportCase { case, into, name }) => {
            std::process::exit(cli::import_case(&case, &into, name.as_deref()))
        }
        Some(Command::ImportMesh { case, format, from }) => {
            logging::init();
            std::process::exit(cli::import_mesh(&case, &format, &from));
        }
        Some(Command::PeriodicityCheck {
            case,
            tolerance,
            density,
        }) => {
            logging::init();
            std::process::exit(cli::periodicity_check(&case, tolerance, density));
        }
        Some(Command::DecompositionPreview {
            case,
            cores,
            method,
            openfoam,
        }) => {
            logging::init();
            std::process::exit(cli::decomposition_preview(
                &case,
                cores,
                &method,
                openfoam.as_deref(),
            ));
        }
        Some(Command::ShockCheck {
            case,
            mach,
            nose_radius,
            body,
        }) => {
            logging::init();
            std::process::exit(cli::shock_check(&case, mach, nose_radius, &body));
        }
        Some(Command::ForwardStepCase(args)) => {
            logging::init();
            std::process::exit(cli::forward_step_case(&args));
        }
        Some(Command::TransonicAirfoil {
            case,
            solver,
            report,
            mach,
            alpha,
            transits,
            sector_cells,
            radial_cells,
            outer_radius,
        }) => {
            logging::init();
            let overrides = cli::TransonicOverrides {
                mach,
                alpha,
                transits,
                sector_cells,
                radial_cells,
                outer_radius,
            };
            std::process::exit(cli::transonic_airfoil(&case, &solver, report, &overrides));
        }
        Some(Command::PulseCase {
            case,
            outlet,
            relaxation_length,
            report,
        }) => {
            logging::init();
            std::process::exit(cli::pulse_case(&case, &outlet, relaxation_length, report));
        }
        Some(Command::PorousCase {
            case,
            darcy,
            forchheimer,
            zone_length,
            screen_k,
            velocity,
            report,
        }) => {
            logging::init();
            std::process::exit(cli::porous_case(
                &case,
                darcy,
                forchheimer,
                zone_length,
                screen_k,
                velocity,
                report,
            ));
        }
        Some(Command::AblCase {
            case,
            u_ref,
            z_ref,
            z0,
            displacement,
        }) => {
            logging::init();
            std::process::exit(cli::abl_case(
                &case,
                case_writer::abl::AblSpec {
                    u_ref_m_s: u_ref,
                    z_ref_m: z_ref,
                    z0_m: z0,
                    d_m: displacement,
                    ..case_writer::abl::AblSpec::default()
                },
            ));
        }
        Some(Command::GpuOptions {
            distribution,
            prefix,
        }) => {
            logging::init();
            std::process::exit(app::gpu_option::cli(distribution.as_deref(), &prefix));
        }
        Some(Command::Su2Case { case, first_order }) => {
            logging::init();
            std::process::exit(app::su2_case::cli_case(&case, first_order));
        }
        Some(Command::Su2Run { case }) => {
            logging::init();
            std::process::exit(app::su2_case::cli_run(&case));
        }
        Some(Command::Su2Compare { case, limit }) => {
            logging::init();
            std::process::exit(app::su2_case::cli_compare(&case, limit));
        }
        Some(Command::HypersonicPlate {
            case,
            report,
            mach,
            wall_temperature,
            transits,
            plate_cells,
            height_cells,
            constant_properties,
        }) => {
            logging::init();
            let mut spec = case_writer::hypersonic_plate::HypersonicPlateSpec {
                constant_properties,
                ..Default::default()
            };
            if let Some(v) = mach {
                spec.mach = v;
            }
            if let Some(v) = wall_temperature {
                spec.wall_temperature_k = v;
            }
            if let Some(v) = transits {
                spec.transits = v;
            }
            if let Some(v) = plate_cells {
                spec.plate_cells = v;
            }
            if let Some(v) = height_cells {
                spec.height_cells = v;
            }
            std::process::exit(cli::hypersonic_plate(&case, &spec, report));
        }
        Some(Command::WedgeShock {
            case,
            report,
            mach,
            theta,
            cell,
        }) => {
            logging::init();
            let mut spec = meshing::wedge_shock::WedgeSpec::default();
            if let Some(v) = mach {
                spec.mach = v;
            }
            if let Some(v) = theta {
                spec.theta_deg = v;
            }
            if let Some(v) = cell {
                spec.cell_m = v;
            }
            std::process::exit(cli::wedge_shock(&case, &spec, report));
        }
        Some(Command::FanCurve {
            cases,
            inlet,
            outlet,
            density,
            reference,
            out,
        }) => {
            logging::init();
            let out = out.unwrap_or_else(|| {
                cases
                    .first()
                    .and_then(|c| c.parent())
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default()
            });
            std::process::exit(cli::fan_curve(
                &cases,
                &inlet,
                &outlet,
                density,
                reference.as_deref(),
                &out,
            ));
        }
        Some(Command::MultiRotor {
            case,
            report,
            rpm,
            radius,
            blades,
            pitch,
            inflow,
            revolutions,
            duct_iterations,
        }) => {
            logging::init();
            let mut spec = meshing::multi_rotor::MultiRotorSpec::default();
            if let Some(rates) = rpm {
                // One rotor per rate, named A, B, ... side by side, 3 radii apart, centred.
                let n = rates.len().max(1);
                let template = spec.rotors[0].clone();
                spec.rotors = rates
                    .iter()
                    .enumerate()
                    .map(|(i, &rpm)| meshing::multi_rotor::RotorSpec {
                        name: ((b'A' + (i % 26) as u8) as char).to_string(),
                        centre_m: [
                            0.0,
                            (i as f64 - (n as f64 - 1.0) / 2.0) * 3.0 * radius.unwrap_or(0.2),
                            0.0,
                        ],
                        rpm,
                        ..template.clone()
                    })
                    .collect();
            }
            for r in &mut spec.rotors {
                if let Some(v) = radius {
                    r.radius_m = v;
                }
                if let Some(v) = blades {
                    r.blades = v;
                }
                if let Some(v) = pitch {
                    r.pitch_deg = v;
                }
            }
            if let Some(v) = inflow {
                spec.inflow_m_s = v;
            }
            if let Some(v) = revolutions {
                spec.revolutions = v;
            }
            spec.duct_iterations = duct_iterations;
            std::process::exit(cli::multi_rotor(&case, &spec, report));
        }
        Some(Command::BluntBody {
            case,
            report,
            gas,
            flux,
            mach,
            round_cells,
            outward_cells,
            shock_fit_from,
            compare,
        }) => {
            logging::init();
            let gas = match gas.as_str() {
                "perfect" => meshing::blunt_body::BluntGas::Perfect,
                "variable-cp" => meshing::blunt_body::BluntGas::VariableCp,
                other => {
                    eprintln!(
                        "{}",
                        ui_text::tr!("main.error_unknown_gas_use_perfect_or", other = other)
                    );
                    std::process::exit(2);
                }
            };
            let flux = match flux.as_str() {
                "kurganov" => meshing::blunt_body::FluxScheme::Kurganov,
                "tadmor" => meshing::blunt_body::FluxScheme::Tadmor,
                other => {
                    eprintln!(
                        "{}",
                        ui_text::tr!("main.error_unknown_flux_use_kurganov_or", other = other)
                    );
                    std::process::exit(2);
                }
            };
            let mut spec = meshing::blunt_body::BluntSpec {
                gas,
                flux,
                ..meshing::blunt_body::BluntSpec::default()
            };
            if let Some(v) = mach {
                spec.mach = v;
            }
            if let Some(v) = round_cells {
                spec.tangential_cells = v;
            }
            if let Some(v) = outward_cells {
                spec.radial_cells = v;
            }
            std::process::exit(cli::blunt_body(
                &case,
                &spec,
                report,
                shock_fit_from.as_deref(),
                compare.as_deref(),
            ));
        }
        Some(Command::PulsatingSphere {
            case,
            report,
            ka,
            periods,
            observer,
        }) => {
            logging::init();
            let mut spec = meshing::pulsating_sphere::PulsatingSpec::default();
            if let Some(v) = ka {
                spec.ka = v;
            }
            if let Some(v) = periods {
                spec.periods = v;
            }
            if let Some(v) = observer {
                spec.observer_radii = v;
            }
            std::process::exit(cli::pulsating_sphere(&case, &spec, report));
        }
        Some(Command::FsiFlap {
            case,
            report,
            end_time,
        }) => {
            logging::init();
            let mut spec = meshing::fsi_flap::FlapSpec::default();
            if let Some(v) = end_time {
                spec.end_time_s = v;
            }
            std::process::exit(cli::fsi_flap(&case, &spec, report));
        }
        Some(Command::StoreSeparation {
            case,
            release,
            report,
            start_time,
            end_time,
            coarsen,
        }) => {
            logging::init();
            let mut spec = meshing::store_separation::StoreSpec::default();
            if let Some(v) = start_time {
                spec.start_time_s = v;
            }
            if let Some(v) = end_time {
                spec.end_time_s = v;
            }
            if let Some(c) = coarsen {
                let c = c.min(spec.wing_level);
                spec.wing_level -= c;
                spec.store_level -= c;
                spec.fin_level -= c;
                spec.path_level -= c.min(spec.path_level);
            }
            std::process::exit(cli::store_separation(&case, &spec, release, report));
        }
        Some(Command::RotorPerformance {
            case,
            patches,
            radius,
            rpm,
            axis,
            origin,
            speed,
            density,
        }) => {
            logging::init();
            let vec3 = |v: Option<Vec<f64>>, default: [f64; 3]| match v {
                Some(v) if v.len() == 3 => [v[0], v[1], v[2]],
                _ => default,
            };
            let rotor = post_processing::rotor_performance::RotorSetup {
                radius_m: radius,
                omega_rad_s: rpm * 2.0 * std::f64::consts::PI / 60.0,
                axis: vec3(axis, [0.0, 0.0, 1.0]),
                axial_speed_m_s: speed,
                density_kg_m3: density,
            };
            std::process::exit(cli::rotor_performance(
                &case,
                &patches,
                vec3(origin, [0.0; 3]),
                &rotor,
            ));
        }
        Some(Command::RotorSweep {
            base,
            out,
            kind,
            values,
            radius,
            fixed,
            report,
            patches,
            axis,
            origin,
            density,
        }) => {
            logging::init();
            use run_control::rotor_sweep::SweepKind;
            let vec3 = |v: Option<Vec<f64>>, default: [f64; 3]| match v {
                Some(v) if v.len() == 3 => [v[0], v[1], v[2]],
                _ => default,
            };
            let sweep = run_control::rotor_sweep::RotorSweep {
                kind: match kind.as_str() {
                    "tip-speed-ratio" => SweepKind::TipSpeedRatio,
                    "advance-ratio" => SweepKind::AdvanceRatio,
                    _ => SweepKind::RotationRate,
                },
                values,
                radius_m: radius,
                fixed,
            };
            std::process::exit(cli::rotor_sweep(&cli::RotorSweepArgs {
                base: &base,
                out: &out,
                sweep,
                report,
                patches: &patches,
                axis: vec3(axis, [0.0, 0.0, 1.0]),
                origin: vec3(origin, [0.0; 3]),
                density,
            }));
        }
        Some(Command::FlatPlate {
            case,
            report,
            tu,
            speed,
            length,
            cell_x,
        }) => {
            logging::init();
            let mut spec = meshing::flat_plate_transition::PlateSpec::default();
            if let Some(v) = tu {
                spec.tu_percent = v;
            }
            if let Some(v) = speed {
                spec.u_inf_m_s = v;
            }
            if let Some(v) = length {
                spec.length_m = v;
            }
            if let Some(v) = cell_x {
                spec.cell_x_m = v;
            }
            std::process::exit(cli::flat_plate(&case, &spec, report));
        }
        Some(Command::ActuatorDisk {
            case,
            report,
            ct,
            speed,
            radius,
            wind_tunnel,
            refine,
            blade_element,
            cell_size,
            pitch,
        }) => {
            logging::init();
            if blade_element {
                let mut rotor = meshing::wind_tunnel_rotor::TunnelRotorSpec::default();
                if let Some(v) = cell_size {
                    rotor.cell_m = v;
                }
                rotor.fixed_theta0_deg = pitch;
                std::process::exit(cli::wind_tunnel_rotor(&case, &rotor, report));
            }
            let mut spec = if wind_tunnel {
                meshing::wind_tunnel_wake::tunnel_spec()
            } else {
                meshing::actuator_disk::DiskSpec::default()
            };
            if let Some(v) = ct {
                spec.thrust_coefficient = v;
            }
            if let Some(v) = speed {
                spec.u_inf_m_s = v;
            }
            if let Some(v) = radius {
                spec.radius_m = v;
            }
            if let Some(k) = refine.filter(|k| (1..=8).contains(k)) {
                spec.radial_cells *= k;
                spec.downstream_cells *= k;
            }
            std::process::exit(cli::actuator_disk(&case, &spec, report));
        }
        Some(Command::ActuatorLine { case, report, lift }) => {
            logging::init();
            let mut spec = meshing::actuator_line::LineSpec::default();
            if let Some(v) = lift {
                spec.lift_over_rho = v;
            }
            std::process::exit(cli::actuator_line(&case, &spec, report));
        }
        Some(Command::RampInlet {
            case,
            report,
            mach,
            turn1,
            turn2,
            cell,
        }) => {
            logging::init();
            let mut spec = meshing::ramp_inlet::RampSpec::default();
            if let Some(v) = mach {
                spec.mach = v;
            }
            if let Some(v) = turn1 {
                spec.delta1_deg = v;
            }
            if let Some(v) = turn2 {
                spec.delta2_deg = v;
            }
            if let Some(v) = cell {
                spec.cell_m = v;
            }
            std::process::exit(cli::ramp_inlet(&case, &spec, report));
        }
        Some(Command::InletAnalysis {
            case,
            axis,
            position,
            cut_axis,
            range,
            pressure,
            temperature,
            mach,
            capture_area,
        }) => {
            logging::init();
            std::process::exit(cli::inlet_analysis(
                &case,
                &axis,
                position,
                &cut_axis,
                &range,
                (pressure, temperature, mach),
                capture_area,
            ));
        }
        Some(Command::FallingSphere {
            case,
            report,
            diameter,
            density,
            prescribed_speed,
            spin,
        }) => {
            logging::init();
            if spin {
                let mut spec = meshing::spinning_sphere::SpinSpec::default();
                if let Some(v) = diameter {
                    spec.diameter_m = v;
                }
                if let Some(v) = density {
                    spec.sphere_density_kg_m3 = v;
                }
                std::process::exit(cli::spinning_sphere(&case, &spec, report));
            }
            let mut spec = meshing::falling_sphere::SphereSpec::default();
            if let Some(v) = diameter {
                spec.diameter_m = v;
            }
            if let Some(v) = density {
                spec.sphere_density_kg_m3 = v;
            }
            std::process::exit(cli::falling_sphere(&case, &spec, report, prescribed_speed));
        }
        Some(Command::HoverRotor {
            case,
            report,
            collective,
            rpm,
            level,
            layers,
            edge_levels,
            iterations,
            first_order,
            althoff,
        }) => {
            logging::init();
            let mut spec = if althoff {
                meshing::hover_rotor::HoverSpec::althoff_baseline()
            } else {
                meshing::hover_rotor::HoverSpec::default()
            };
            if let Some(v) = layers {
                spec.layers = v;
            }
            if let Some(v) = edge_levels {
                spec.edge_levels = v;
            }
            if let Some(v) = collective {
                spec.collective_deg = v;
            }
            if let Some(v) = rpm {
                spec.rpm = v;
            }
            if let Some(v) = level {
                spec.surface_level = v;
            }
            if let Some(v) = iterations {
                spec.iterations = v;
            }
            spec.second_order = !first_order;
            std::process::exit(cli::hover_rotor(&case, &spec, report));
        }
        Some(Command::NozzleCase {
            case,
            report,
            pressure_ratio,
            ambient_pressure,
            area_ratio,
            plume_length,
            plume_height,
        }) => {
            logging::init();
            let mut spec = meshing::nozzle_thrust::NozzleSpec::default();
            if let Some(v) = plume_length {
                spec.plume_length_exit_heights = v;
            }
            if let Some(v) = plume_height {
                spec.plume_height_exit_heights = v;
            }
            if let Some(v) = area_ratio {
                spec.area_ratio = v;
                spec.pressure_ratio = spec.design_pressure_ratio();
            }
            if let Some(v) = ambient_pressure {
                spec.ambient_pressure_pa = v;
            }
            if let Some(v) = pressure_ratio {
                spec.pressure_ratio = v;
            }
            std::process::exit(cli::nozzle_case(&case, &spec, report));
        }
        Some(Command::HeatedPlate {
            case,
            heat_flux,
            solid_thickness,
            solid_conductivity,
            fluid_thickness,
            report,
        }) => {
            logging::init();
            std::process::exit(cli::heated_plate(
                &case,
                &case_writer::heated_plate::HeatedPlateSpec {
                    heat_flux_w_m2: heat_flux,
                    solid_thickness_m: solid_thickness,
                    solid_conductivity,
                    fluid_thickness_m: fluid_thickness,
                    ..case_writer::heated_plate::HeatedPlateSpec::default()
                },
                report,
            ));
        }
        Some(Command::VenturiCase {
            case,
            inlet_diameter,
            throat_diameter,
            converging_length,
            diverging_length,
            inlet_velocity,
            outlet_pressure,
        }) => {
            logging::init();
            std::process::exit(cli::venturi_case(
                &case,
                &case_writer::venturi::VenturiSpec {
                    inlet_diameter_m: inlet_diameter,
                    throat_diameter_m: throat_diameter,
                    converging_length_m: converging_length,
                    diverging_length_m: diverging_length,
                    inlet_velocity_m_s: inlet_velocity,
                    outlet_pressure_pa: outlet_pressure,
                },
            ));
        }
        Some(Command::CompressCase {
            case,
            apply,
            restore,
        }) => {
            logging::init();
            match app::case_compression::run(&case, apply, restore) {
                Ok(text) => {
                    println!("{text}");
                    std::process::exit(EXIT_SUCCESS);
                }
                Err(e) => {
                    eprintln!("{}", ui_text::tr!("main.error", e = e));
                    std::process::exit(cli::EXIT_OPERATIONAL_FAILURE);
                }
            }
        }
        Some(Command::InSituCase {
            case,
            slices,
            fields,
            every,
            full_every,
            off,
        }) => {
            logging::init();
            match app::in_situ_case::run(&app::in_situ_case::Request {
                case: &case,
                slices: &slices,
                fields: &fields,
                every,
                full_every,
                off,
            }) {
                Ok(text) => {
                    println!("{text}");
                    std::process::exit(EXIT_SUCCESS);
                }
                Err((invalid, e)) => {
                    eprintln!("{}", ui_text::tr!("main.error", e = e));
                    std::process::exit(if invalid {
                        cli::EXIT_INVALID_INVOCATION
                    } else {
                        cli::EXIT_OPERATIONAL_FAILURE
                    });
                }
            }
        }
        Some(Command::ClusterJob {
            case,
            scheduler,
            ranks,
            nodes,
            wall_time,
            queue,
            account,
            solver,
            bashrc,
            name,
        }) => {
            logging::init();
            let name = name.unwrap_or_else(|| {
                case.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let spec = run_control::cluster::JobSpec {
                name,
                ranks,
                nodes,
                wall_time,
                queue,
                account,
                solver,
                bashrc,
            };
            std::process::exit(cli::print_cluster_result(app::cluster_cli::job(
                &case, &scheduler, &spec,
            )));
        }
        Some(Command::ClusterRun {
            case,
            to,
            scheduler,
            ranks,
            nodes,
            wall_time,
            queue,
            account,
            solver,
            bashrc,
            poll_seconds,
        }) => {
            logging::init();
            let name = case
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let spec = run_control::cluster::JobSpec {
                name,
                ranks,
                nodes,
                wall_time,
                queue,
                account,
                solver: String::new(),
                bashrc,
            };
            let settings =
                app::cluster_cli::run_settings(&case, &scheduler, spec, solver, poll_seconds);
            let result = app::cluster_cli::run(
                &case,
                &to,
                &settings,
                &run_control::cluster_run::SshTransport,
                app::network_policy::Policy::default_dir().as_deref(),
                &mut |line| println!("{line}"),
                &mut |line| eprintln!("{line}"),
            );
            std::process::exit(cli::print_cluster_result(result));
        }
        Some(Command::ClusterPush { case, to }) => {
            logging::init();
            std::process::exit(cli::print_cluster_result(app::cluster_cli::push(
                &case,
                &to,
                app::network_policy::Policy::default_dir().as_deref(),
            )));
        }
        Some(Command::ClusterPull { from, into }) => {
            logging::init();
            std::process::exit(cli::print_cluster_result(app::cluster_cli::pull(
                &from,
                &into,
                app::network_policy::Policy::default_dir().as_deref(),
            )));
        }
        Some(Command::ClusterSubmit { case, scheduler }) => {
            logging::init();
            std::process::exit(cli::print_cluster_result(app::cluster_cli::submit(
                &case,
                &scheduler,
                app::network_policy::Policy::default_dir().as_deref(),
            )));
        }
        Some(Command::AccessLog { lines }) => {
            logging::init();
            match app::network_policy::Policy::default_dir() {
                Some(dir) => {
                    for line in app::access_log::tail(&dir, lines) {
                        println!("{line}");
                    }
                    std::process::exit(EXIT_SUCCESS);
                }
                None => {
                    eprintln!(
                        "{}",
                        ui_text::tr!("main.error_this_account_has_no_settings")
                    );
                    std::process::exit(cli::EXIT_OPERATIONAL_FAILURE);
                }
            }
        }
        Some(Command::StudyDerivatives {
            study,
            out,
            sweep,
            alpha_param,
            beta_param,
            alpha0,
            beta0,
            axes,
        }) => {
            logging::init();
            std::process::exit(cli::study_derivatives(
                &study,
                &out,
                &sweep,
                &alpha_param,
                &beta_param,
                alpha0,
                beta0,
                &axes,
            ));
        }
        Some(Command::ExportAlder {
            case,
            out,
            loads,
            surface,
            ..
        }) => {
            logging::init();
            std::process::exit(cli::export_alder(&case, &out, &loads, surface));
        }
        Some(Command::Compare { first, second, out }) => {
            logging::init();
            std::process::exit(cli::compare(&first, &second, out.as_deref()));
        }
        Some(Command::Average {
            case,
            from,
            field,
            probe,
            component,
        }) => {
            logging::init();
            std::process::exit(cli::average(
                &case,
                &cli::AverageArgs {
                    from,
                    field: field.as_deref(),
                    probe,
                    component: component.as_deref(),
                },
            ));
        }
        Some(Command::Spectrum {
            case,
            field,
            probe,
            component,
            from,
            out,
        }) => {
            logging::init();
            std::process::exit(cli::spectrum(
                &case,
                &out,
                &cli::SpectrumArgs {
                    field: &field,
                    probe,
                    component: component.as_deref(),
                    from,
                },
            ));
        }
        Some(Command::OGrid {
            case,
            radius,
            outer_radius,
            span,
            sectors,
            radial_cells,
            cells_per_sector,
            span_cells,
            radial_grading,
            overwrite,
        }) => {
            logging::init();
            std::process::exit(cli::o_grid(
                &case,
                &meshing::block_mesh::OGrid {
                    radius,
                    outer_radius,
                    span,
                    sectors,
                    radial_cells,
                    cells_per_sector,
                    span_cells,
                    radial_grading,
                },
                overwrite,
            ));
        }
        Some(Command::AirfoilGrid {
            case,
            chord,
            thickness,
            outer_radius,
            span,
            radial_cells,
            cells_per_sector,
            radial_grading,
            plane,
            overwrite,
        }) => {
            logging::init();
            std::process::exit(cli::airfoil_grid(
                &case,
                &meshing::block_mesh::AirfoilOGrid {
                    chord,
                    thickness,
                    outer_radius,
                    span,
                    radial_cells,
                    cells_per_sector,
                    radial_grading,
                    blunt_trailing_edge: false,
                },
                plane == "xz",
                overwrite,
            ));
        }
        Some(Command::WedgePipe {
            case,
            radius,
            length,
            angle,
            radial_cells,
            axial_cells,
            radial_grading,
            overwrite,
        }) => {
            logging::init();
            std::process::exit(cli::wedge_pipe(
                &case,
                &meshing::block_mesh::WedgePipe {
                    radius,
                    length,
                    angle_deg: angle,
                    radial_cells,
                    axial_cells,
                    radial_grading,
                },
                overwrite,
            ));
        }
        Some(Command::ExportLoads { case, out, loads }) => {
            logging::init();
            std::process::exit(cli::export_loads(&case, &out, &loads));
        }
        Some(Command::ExportPolar { cases, out }) => {
            logging::init();
            std::process::exit(cli::export_polar(&cases, &out));
        }
        Some(command @ Command::RunScript { .. }) => {
            logging::init();
            let options = command.headless_options().unwrap_or_default();
            let Command::RunScript { file, .. } = command else {
                unreachable!("matched RunScript above");
            };
            std::process::exit(cli::run_script(&file, &options));
        }
        None => {
            logging::init();
            if let Some(dir) = &cli.app_data {
                if let Err(message) = cli::prepare_app_data(dir) {
                    eprintln!("{message}");
                    std::process::exit(cli::EXIT_INVALID_INVOCATION);
                }
            }
            gui::run(cli.app_data, cli.backend);
        }
    }
}
