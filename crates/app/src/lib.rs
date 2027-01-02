pub mod access_log;
pub mod action_script;
pub mod app_settings;
pub mod branch_case;
pub mod cad_link;
pub mod case_compression;
pub mod case_export;
pub mod case_files;
pub mod case_import;
pub mod case_snapshots;
pub mod case_templates;
pub mod cell_query;
pub mod chemkin_import;
pub mod cli;
pub mod cli_help;
pub mod cluster_cli;
pub mod command_palette;
pub mod compare_study;
pub mod console_attach;
pub mod crash_report;
pub mod evidence_package;
pub mod example_library;
pub mod export_stamp;
pub mod gpu_option;
#[cfg(test)]
mod gpu_probe;
pub mod gui;
pub mod help_page;
pub mod history_actions;
pub mod history_requests;
pub mod in_situ_case;
pub mod keymap;
pub mod known_problems;
pub mod logging;
pub mod measured_data;
pub mod mesh_currency;
pub mod mesh_export;
pub mod network_policy;
pub mod option_help;
pub mod option_hints;
pub mod option_panel;
pub mod parametric_cad;
pub mod picking;
pub mod plugins;
pub mod project;
pub mod project_openfoam;
pub mod project_search;
pub mod project_state;
pub mod recent_projects;
pub mod recover_compare;
pub mod report_charts;
pub mod run_notification;
pub mod run_pipeline;
pub mod save_as;
pub mod screens;
pub mod session_end;
pub mod setup_file;
pub mod single_instance;
pub mod stability_derivatives;
pub mod state_compare;
pub mod state_file;
pub mod state_history;
pub mod status_bar;
pub mod study_design;
pub mod study_merge;
pub mod study_results;
pub mod study_run;
pub mod su2_case;
pub mod test_support;
pub mod theme;
pub mod theme_file;
pub mod tour;
pub mod update_http;
pub mod validation;
pub mod validation_cases;
pub mod version_description;
pub mod view_menu;
pub mod viewport;
pub mod vv_inputs;
pub mod widgets;
pub mod wiki_link;
pub mod window_close;
pub mod window_min_size;
pub mod window_placement;
pub mod workflow_state;

/// MIL-03: this build's identifier (the source commit, or `ORION_BUILD_ID` from the release
/// pipeline; "unknown" when neither was available at build time).
pub const BUILD_ID: &str = env!("ORION_BUILD_ID");

/// MIL-03: the configuration identity of an export made from `case_dir`. The OpenFOAM version
/// comes from the case's own solver log when it names one (what actually ran), else from the
/// installation chosen in Settings > OpenFOAM; the WSL2 distribution is the chosen one's.
pub fn config_identity(
    case_dir: &std::path::Path,
    chosen: Option<&wsl2_bridge::OpenFoamInstallation>,
) -> post_processing::provenance::ConfigIdentity {
    use post_processing::provenance;
    let openfoam = provenance::openfoam_version_from_logs(case_dir)
        .map(|v| ui_text::tr!("lib.openfoam_from_the_solver_log", v = v))
        .or_else(|| {
            chosen.map(|i| {
                ui_text::tr!(
                    "lib.chosen_in_settings_openfoam",
                    display_name = i.version.display_name()
                )
            })
        });
    provenance::ConfigIdentity {
        orion_version: env!("CARGO_PKG_VERSION").to_string(),
        build_id: BUILD_ID.to_string(),
        openfoam,
        wsl_distribution: chosen.map(|i| i.distribution.clone()),
        inputs_sha256: provenance::case_inputs_sha256(case_dir),
    }
}
