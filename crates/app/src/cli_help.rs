//! `orion --help`: the commands in groups, one plain line each, with no requirement or test
//! codes in any help text (`orion <command> --help` keeps the full description, also without
//! them). Applied to the derived command in `cli::parse`.

use clap::{Command, CommandFactory};
use regex::Regex;
use std::sync::LazyLock;

/// The command groups of `orion --help`: a heading, then each command with its one-line summary.
/// Every subcommand must be listed once (a test checks this).
pub const GROUPS: &[(ui_text::Text, &[(&str, ui_text::Text)])] = &[
    (
        ui_text::text!("cli_help.run_cases"),
        &[
            (
                "run-script",
                ui_text::text!("cli_help.run_one_or_more_cases_with"),
            ),
            (
                "run-container",
                ui_text::text!("cli_help.run_a_case_in_the_openfoam"),
            ),
            (
                "validate",
                ui_text::text!("cli_help.run_a_validation_case_and_compare"),
            ),
            (
                "check-references",
                ui_text::text!("cli_help.check_the_written_definition_of_each"),
            ),
            (
                "decomposition-preview",
                ui_text::text!("cli_help.preview_how_a_mesh_splits_across"),
            ),
            (
                "time-step-study",
                ui_text::text!("cli_help.time_step_convergence_study_of_a"),
            ),
            (
                "compare-study",
                ui_text::text!("cli_help.compare_schemes_or_turbulence_models_on"),
            ),
            (
                "cluster-job",
                ui_text::text!("cli_help.write_a_slurm_or_pbs_job"),
            ),
            (
                "cluster-run",
                ui_text::text!("cli_help.run_a_case_on_a_slurm"),
            ),
            (
                "cluster-push",
                ui_text::text!("cli_help.copy_a_case_to_a_cluster"),
            ),
            (
                "cluster-pull",
                ui_text::text!("cli_help.copy_a_case_back_from_a"),
            ),
            (
                "cluster-submit",
                ui_text::text!("cli_help.submit_the_job_script_of_a"),
            ),
            (
                "in-situ-case",
                ui_text::text!("cli_help.make_a_case_write_only_chosen"),
            ),
            (
                "compress-case",
                ui_text::text!("cli_help.compress_or_restore_the_time_folders"),
            ),
            (
                "access-log",
                ui_text::text!("cli_help.show_the_access_log_of_starts"),
            ),
            (
                "gpu-options",
                ui_text::text!("cli_help.say_whether_a_gpu_solver_option"),
            ),
        ],
    ),
    (
        ui_text::text!("cli_help.write_a_case"),
        &[
            (
                "o-grid",
                ui_text::text!("cli_help.write_an_o_grid_around_a"),
            ),
            (
                "airfoil-grid",
                ui_text::text!("cli_help.write_a_2d_o_grid_around"),
            ),
            (
                "wedge-pipe",
                ui_text::text!("cli_help.write_an_axisymmetric_wedge_pipe_mesh"),
            ),
            (
                "pipe-case",
                ui_text::text!("cli_help.write_a_straight_pipe_flow_case"),
            ),
            (
                "bend-case",
                ui_text::text!("cli_help.write_a_90_degree_pipe_bend"),
            ),
            (
                "venturi-case",
                ui_text::text!("cli_help.write_a_venturi_cavitation_case"),
            ),
            (
                "nozzle-case",
                ui_text::text!("cli_help.write_a_converging_diverging_nozzle_case"),
            ),
            (
                "wedge-shock",
                ui_text::text!("cli_help.write_a_mach_3_wedge_oblique"),
            ),
            (
                "blunt-body",
                ui_text::text!("cli_help.write_a_mach_10_blunt_body"),
            ),
            (
                "multi-rotor",
                ui_text::text!("cli_help.write_a_case_with_several_rotors"),
            ),
            (
                "flat-plate",
                ui_text::text!("cli_help.write_a_flat_plate_transition_case"),
            ),
            (
                "actuator-disk",
                ui_text::text!("cli_help.write_an_actuator_disk_case"),
            ),
            (
                "falling-sphere",
                ui_text::text!("cli_help.write_a_sphere_falling_in_still"),
            ),
            (
                "hover-rotor",
                ui_text::text!("cli_help.write_the_caradonna_tung_hovering_rotor"),
            ),
            (
                "su2-case",
                ui_text::text!("cli_help.write_an_su2_mesh_and_configuration"),
            ),
            (
                "su2-run",
                ui_text::text!("cli_help.run_su2_on_a_case_written"),
            ),
            (
                "su2-compare",
                ui_text::text!("cli_help.compare_the_su2_and_openfoam_drag"),
            ),
            (
                "hypersonic-plate",
                ui_text::text!("cli_help.write_the_reference_hypersonic_flat_plate"),
            ),
            (
                "transonic-airfoil",
                ui_text::text!("cli_help.write_the_reference_transonic_airfoil"),
            ),
            (
                "forward-step-case",
                ui_text::text!("cli_help.write_a_forward_facing_step_case"),
            ),
            (
                "pulse-case",
                ui_text::text!("cli_help.write_a_1d_acoustic_pulse_case"),
            ),
            (
                "porous-case",
                ui_text::text!("cli_help.write_a_1d_porous_zone_or"),
            ),
            (
                "abl-case",
                ui_text::text!("cli_help.write_a_flat_terrain_atmospheric_boundary"),
            ),
            (
                "heated-plate",
                ui_text::text!("cli_help.write_a_conjugate_heat_transfer_case"),
            ),
            (
                "droplet-case",
                ui_text::text!("cli_help.write_the_droplet_tracking_files_for"),
            ),
            (
                "new-case",
                ui_text::text!("cli_help.write_a_ready_to_run_case"),
            ),
            (
                "branch-case",
                ui_text::text!("cli_help.copy_a_case_with_one_parameter"),
            ),
        ],
    ),
    (
        ui_text::text!("cli_help.read_results"),
        &[
            (
                "compare",
                ui_text::text!("cli_help.compare_two_runs_as_a_difference"),
            ),
            (
                "fan-curve",
                ui_text::text!("cli_help.print_a_fan_curve_from_solved"),
            ),
            (
                "rotor-performance",
                ui_text::text!("cli_help.print_a_rotor_s_performance"),
            ),
            (
                "rotor-sweep",
                ui_text::text!("cli_help.make_the_cases_of_a_rotor"),
            ),
            (
                "average",
                ui_text::text!("cli_help.time_average_and_rms_of_a"),
            ),
            (
                "spectrum",
                ui_text::text!("cli_help.frequency_spectrum_of_a_probe_signal"),
            ),
            (
                "flow-balance",
                ui_text::text!("cli_help.mass_momentum_and_pressure_balance_of"),
            ),
            (
                "scalar-balance",
                ui_text::text!("cli_help.scalar_flow_balance_of_a_solved"),
            ),
            (
                "symmetry-check",
                ui_text::text!("cli_help.check_that_a_symmetric_case_gives"),
            ),
            (
                "periodicity-check",
                ui_text::text!("cli_help.check_that_a_periodic_case_gives"),
            ),
            (
                "shock-check",
                ui_text::text!("cli_help.check_the_shock_zone_against_the"),
            ),
            (
                "ice-shape",
                ui_text::text!("cli_help.grow_the_analytical_ice_shape_of"),
            ),
            (
                "gas-properties",
                ui_text::text!("cli_help.print_a_gas_model_s_properties"),
            ),
        ],
    ),
    (
        ui_text::text!("cli_help.export_and_share"),
        &[
            (
                "export-case",
                ui_text::text!("cli_help.export_a_clean_portable_copy_of"),
            ),
            (
                "import-case",
                ui_text::text!("cli_help.make_a_project_from_an_openfoam"),
            ),
            (
                "export-mesh",
                ui_text::text!("cli_help.write_a_case_s_mesh_as"),
            ),
            (
                "import-mesh",
                ui_text::text!("cli_help.read_a_vtk_mesh_folder_into"),
            ),
            (
                "export-polar",
                ui_text::text!("cli_help.export_the_drag_polar_of_finished"),
            ),
            (
                "export-loads",
                ui_text::text!("cli_help.export_surface_pressure_loads_for_a"),
            ),
            (
                "export-alder",
                ui_text::text!("cli_help.write_the_alder_aero_exchange_of"),
            ),
            (
                "import-evidence",
                ui_text::text!("cli_help.read_an_evidence_package_and_write"),
            ),
            (
                "version-description",
                ui_text::text!("cli_help.write_the_software_version_description_of"),
            ),
        ],
    ),
    (
        ui_text::text!("cli_help.studies_and_optimisation"),
        &[
            (
                "merge-studies",
                ui_text::text!("cli_help.merge_two_studies_results_tables"),
            ),
            (
                "study-derivatives",
                ui_text::text!("cli_help.stability_and_control_derivatives_of_a"),
            ),
            (
                "lhs-design",
                ui_text::text!("cli_help.write_a_latin_hypercube_sampling_design"),
            ),
            (
                "propagate-uncertainty",
                ui_text::text!("cli_help.mean_and_variance_of_a_coefficient"),
            ),
            (
                "optimize",
                ui_text::text!("cli_help.optimize_parameters_against_an_objective"),
            ),
            (
                "surrogate",
                ui_text::text!("cli_help.build_a_surrogate_table_of_a"),
            ),
        ],
    ),
    (
        ui_text::text!("cli_help.projects"),
        &[
            ("note", ui_text::text!("cli_help.add_or_show_a_note_or")),
            (
                "search",
                ui_text::text!("cli_help.search_projects_study_cases_and_runs"),
            ),
            (
                "rollback",
                ui_text::text!("cli_help.go_back_to_the_version_replaced"),
            ),
            (
                "plugins",
                ui_text::text!("cli_help.list_the_installed_plugins_and_what"),
            ),
            (
                "apply-mesh-recipe",
                ui_text::text!("cli_help.apply_a_plugin_s_mesh_recipe"),
            ),
            (
                "record-actions",
                ui_text::text!("cli_help.record_a_project_s_actions_as"),
            ),
            (
                "replay-actions",
                ui_text::text!("cli_help.replay_an_action_script_into_a"),
            ),
        ],
    ),
];

/// The codes that name a requirement or a test (`MSH-02`, `ORN-C-005`, `TOR-04-QSCqMYm`).
fn code_pattern() -> &'static str {
    r"(?:TOR-\d+-[A-Za-z0-9]+|ORN-C-\d+|(?:ARC|BAS|GEO|MSH|PHY|ADV|RUN|MON|PST|NUM|INT|PRJ|REL|UIX|VER|MIL|FAA)-\d+(?:\.\d+)?)"
}

/// The patterns `without_codes` applies, in order, with what each match becomes. Compiled once:
/// ARC-03, the command is built on every start, and compiling these for each of its several
/// hundred help texts took most of the time to the first frame.
static CODE_REMOVALS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    let code = code_pattern();
    let group = format!(r"{code}(?:\s*[/,]\s*{code})*");
    [
        (format!(r"\s*\(\s*{group}\s*\)"), ""),
        (format!(r"\s*\(\s*{group}\s*[,;]\s*"), " ("),
        (format!(r"{group}\s*:\s*"), ""),
        (format!(r"{group}\.?\s*"), ""),
        // Tidy what the removals leave behind.
        (r"\.\s*\.".to_string(), "."),
        (r"[ \t]{2,}".to_string(), " "),
        (r"\s+\.".to_string(), "."),
        (r"\(\s+".to_string(), "("),
        (r"\s+\)".to_string(), ")"),
    ]
    .into_iter()
    .map(|(pattern, with)| (Regex::new(&pattern).expect("a fixed pattern"), with))
    .collect()
});

/// `text` without requirement and test codes: a code (or several) in brackets, or leading a
/// sentence with its colon, goes with its punctuation.
pub fn without_codes(text: &str) -> String {
    let mut out = text.to_string();
    for (pattern, with) in CODE_REMOVALS.iter() {
        out = pattern.replace_all(&out, *with).into_owned();
    }
    out.trim().to_string()
}
/// `orion`'s command with the grouped top-level help and every help text free of codes.
pub fn command() -> Command {
    let mut command = crate::cli::Cli::command();
    let names: Vec<String> = command
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .collect();
    // A command nobody has put in a group yet still shows, under "More commands", with the
    // first sentence of its own description.
    let more: Vec<(String, String)> = command
        .get_subcommands()
        .filter(|s| !s.is_hide_set() && summary(s.get_name()).is_none())
        .map(|s| {
            let about = s.get_about().map(|a| a.to_string()).unwrap_or_default();
            let about = without_codes(&about);
            let first = about.split(". ").next().unwrap_or("").trim_end_matches('.');
            (s.get_name().to_string(), first.to_string())
        })
        .collect();
    for name in &names {
        command = command.mut_subcommand(name, |sub| {
            // Hidden from the generated list: the grouped list in the template replaces it.
            let sub = clean_texts(sub).hide(true);
            match summary(name) {
                Some(line) => sub.about(line),
                None => sub,
            }
        });
    }
    let command = clean_texts(command);
    let width = names.iter().map(String::len).max().unwrap_or(0) + 2;
    let mut listing = String::new();
    for (heading, entries) in GROUPS {
        listing.push_str(&format!("{heading}:\n"));
        for (name, line) in *entries {
            listing.push_str(&format!("  {name:<width$}{line}\n"));
        }
        listing.push('\n');
    }
    if !more.is_empty() {
        listing.push_str(ui_text::tr!("cli_help.more_commands"));
        for (name, line) in &more {
            listing.push_str(&format!("  {name:<width$}{line}\n"));
        }
        listing.push('\n');
    }
    listing.push_str(ui_text::tr!("cli_help.run_orion_command_help_for_the"));
    command.help_template(ui_text::tr!(
        "cli_help.about_with_newline_usage_heading_usage",
        listing = listing
    ))
}

fn summary(name: &str) -> Option<&'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, entries)| entries.iter())
        .find(|(n, _)| *n == name)
        .map(|(_, line)| line.get())
}

/// The command's own help texts and those of its arguments, without codes.
fn clean_texts(mut command: Command) -> Command {
    if let Some(about) = command.get_about().map(|a| a.to_string()) {
        command = command.about(without_codes(&about));
    }
    if let Some(long) = command.get_long_about().map(|a| a.to_string()) {
        command = command.long_about(without_codes(&long));
    }
    let ids: Vec<clap::Id> = command
        .get_arguments()
        .map(|a| a.get_id().clone())
        .collect();
    for id in ids {
        command = command.mut_arg(id, |arg| {
            let help = arg.get_help().map(|h| h.to_string());
            let long = arg.get_long_help().map(|h| h.to_string());
            let arg = match help {
                Some(h) => arg.help(without_codes(&h)),
                None => arg,
            };
            match long {
                Some(h) => arg.long_help(without_codes(&h)),
                None => arg,
            }
        });
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ARC-03: the help texts are cleaned on every start, so their patterns are built once.
    /// Compiling them per call takes tens of seconds here; reusing them, milliseconds.
    #[test]
    fn test_arc_03_cleaning_many_help_texts_does_not_recompile_the_patterns() {
        let text = "Writes a case (MSH-02). TOR-04-QSCqMYm: and reports it.";
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            assert_eq!(without_codes(text), "Writes a case. and reports it.");
        }
        let took = started.elapsed();
        assert!(took.as_secs() < 5, "1000 help texts took {took:?}");
    }

    #[test]
    fn test_codes_leave_with_their_punctuation() {
        assert_eq!(
            without_codes(
                "MSH-02: write a grid (MSH-06 / PHY-01). TOR-04-QSCqMYm / TOR-01-3Vko3rn."
            ),
            "write a grid."
        );
        assert_eq!(without_codes("ORN-C-005: export"), "export");
        assert_eq!(
            without_codes("the SHA-256 of each file"),
            "the SHA-256 of each file"
        );
        assert_eq!(without_codes("Run it (RUN-01)."), "Run it.");
    }

    /// A name in a group that is no command would show in the help and fail when run.
    #[test]
    fn test_every_listed_command_exists_once() {
        let command = crate::cli::Cli::command();
        let mut listed: Vec<&str> = GROUPS
            .iter()
            .flat_map(|(_, e)| e.iter().map(|(n, _)| *n))
            .collect();
        let before = listed.len();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), before, "a command is listed twice");
        for name in listed {
            assert!(
                command.find_subcommand(name).is_some(),
                "{name} is in a help group but is not a command"
            );
        }
    }

    /// No help page, of the program or of any command, names a requirement or a test.
    #[test]
    fn test_no_help_page_shows_a_requirement_or_test_code() {
        let code = Regex::new(code_pattern()).unwrap();
        let mut command = command();
        let mut pages = vec![command.render_long_help().to_string()];
        let names: Vec<String> = command
            .get_subcommands()
            .map(|s| s.get_name().to_string())
            .collect();
        for name in names {
            let sub = command.find_subcommand_mut(&name).unwrap();
            pages.push(sub.render_long_help().to_string());
        }
        for page in &pages {
            if let Some(found) = code.find(page) {
                let start = found.start().saturating_sub(40);
                panic!(
                    "a help page shows {:?}: ...{}...",
                    found.as_str(),
                    &page[start..(found.end() + 20).min(page.len())]
                );
            }
        }
    }

    #[test]
    fn test_the_top_level_help_is_short_and_grouped() {
        let page = command().render_long_help().to_string();
        assert!(page.contains("Run cases:") && page.contains("Projects:"));
        assert!(page.lines().count() < 125, "{} lines", page.lines().count());
        // The command listing: one short line per command.
        for line in page
            .lines()
            .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        {
            if line.contains("  ") && !line.trim_start().starts_with('-') {
                assert!(line.chars().count() < 100, "a long line: {line}");
            }
        }
    }
}
