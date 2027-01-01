//! `orion --help`: the commands in groups, one plain line each, with no requirement or test
//! codes in any help text (`orion <command> --help` keeps the full description, also without
//! them). Applied to the derived command in `cli::parse`.

use clap::{Command, CommandFactory};
use regex::Regex;

/// The command groups of `orion --help`: a heading, then each command with its one-line summary.
/// Every subcommand must be listed once (a test checks this).
pub const GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Run cases",
        &[
            (
                "run-script",
                "Run one or more cases with no GUI (automation mode)",
            ),
            (
                "run-container",
                "Run a case in the OpenFOAM container image",
            ),
            (
                "validate",
                "Run a validation case and compare with published data",
            ),
            (
                "check-references",
                "Check the written definition of each reference case",
            ),
            (
                "decomposition-preview",
                "Preview how a mesh splits across processors",
            ),
            (
                "time-step-study",
                "Time-step convergence study of a transient case",
            ),
            (
                "compare-study",
                "Compare schemes or turbulence models on one case",
            ),
            ("cluster-job", "Write a Slurm or PBS job script into a case"),
            (
                "cluster-run",
                "Run a case on a Slurm or PBS cluster over SSH",
            ),
            ("cluster-push", "Copy a case to a cluster folder"),
            ("cluster-pull", "Copy a case back from a cluster"),
            ("cluster-submit", "Submit the job script of a cluster case"),
            (
                "in-situ-case",
                "Make a case write only chosen slices and fields",
            ),
            (
                "compress-case",
                "Compress or restore the time folders of a case",
            ),
            (
                "access-log",
                "Show the access log of starts and cluster commands",
            ),
            (
                "gpu-options",
                "Say whether a GPU solver option is available",
            ),
        ],
    ),
    (
        "Write a case",
        &[
            (
                "o-grid",
                "Write an O-grid around a cylinder as a blockMeshDict",
            ),
            (
                "airfoil-grid",
                "Write a 2D O-grid around a NACA 4-digit airfoil",
            ),
            ("wedge-pipe", "Write an axisymmetric (wedge) pipe mesh"),
            ("pipe-case", "Write a straight pipe flow case"),
            ("bend-case", "Write a 90 degree pipe bend case"),
            ("venturi-case", "Write a venturi cavitation case"),
            ("nozzle-case", "Write a converging-diverging nozzle case"),
            ("wedge-shock", "Write a Mach 3 wedge oblique-shock case"),
            ("blunt-body", "Write a Mach 10 blunt body case"),
            (
                "multi-rotor",
                "Write a case with several rotors at their own speeds",
            ),
            ("flat-plate", "Write a flat plate transition case (T3A)"),
            ("actuator-disk", "Write an actuator disk case"),
            ("falling-sphere", "Write a sphere falling in still air case"),
            (
                "hover-rotor",
                "Write the Caradonna-Tung hovering rotor case",
            ),
            (
                "su2-case",
                "Write an SU2 mesh and configuration from a case",
            ),
            ("su2-run", "Run SU2 on a case written by su2-case"),
            ("su2-compare", "Compare the SU2 and OpenFOAM drag of a case"),
            (
                "hypersonic-plate",
                "Write the reference hypersonic flat plate case",
            ),
            (
                "transonic-airfoil",
                "Write the reference transonic airfoil case",
            ),
            (
                "forward-step-case",
                "Write a forward-facing step case (compressible)",
            ),
            ("pulse-case", "Write a 1D acoustic pulse case"),
            (
                "porous-case",
                "Write a 1D porous-zone or screen channel case",
            ),
            (
                "abl-case",
                "Write a flat-terrain atmospheric boundary layer case",
            ),
            (
                "heated-plate",
                "Write a conjugate heat transfer case, a heated plate",
            ),
            ("droplet-case", "Write the droplet tracking files for icing"),
            ("new-case", "Write a ready-to-run case from a template"),
            ("branch-case", "Copy a case with one parameter changed"),
        ],
    ),
    (
        "Read results",
        &[
            ("compare", "Compare two runs as a difference field"),
            ("fan-curve", "Print a fan curve from solved cases"),
            ("rotor-performance", "Print a rotor's performance"),
            (
                "rotor-sweep",
                "Make the cases of a rotor sweep, or plot their curve",
            ),
            ("average", "Time average and RMS of a transient run"),
            ("spectrum", "Frequency spectrum of a probe signal"),
            (
                "flow-balance",
                "Mass, momentum and pressure balance of a solved case",
            ),
            (
                "scalar-balance",
                "Scalar flow balance of a solved pipe case",
            ),
            (
                "symmetry-check",
                "Check that a symmetric case gives a symmetric result",
            ),
            (
                "periodicity-check",
                "Check that a periodic case gives a periodic result",
            ),
            (
                "shock-check",
                "Check the shock zone against the recommended cell size",
            ),
            (
                "ice-shape",
                "Grow the analytical ice shape of a droplet case",
            ),
            (
                "gas-properties",
                "Print a gas model's properties against published values",
            ),
        ],
    ),
    (
        "Export and share",
        &[
            ("export-case", "Export a clean, portable copy of a case"),
            ("import-case", "Make a project from an OpenFOAM case folder"),
            ("export-mesh", "Write a case's mesh as a Gmsh or VTK file"),
            ("import-mesh", "Read a VTK mesh folder into a case"),
            (
                "export-polar",
                "Export the drag polar of finished cases for AVIDES",
            ),
            (
                "export-loads",
                "Export surface pressure loads for a structural tool",
            ),
            (
                "export-alder",
                "Write the ALDER aero exchange of a finished case",
            ),
            (
                "import-evidence",
                "Read an evidence package and write its case",
            ),
            (
                "version-description",
                "Write the software version description of this build",
            ),
        ],
    ),
    (
        "Studies and optimisation",
        &[
            ("merge-studies", "Merge two studies' results tables"),
            (
                "study-derivatives",
                "Stability and control derivatives of a finished study",
            ),
            ("lhs-design", "Write a Latin hypercube sampling design"),
            (
                "propagate-uncertainty",
                "Mean and variance of a coefficient over a sampled study",
            ),
            ("optimize", "Optimize parameters against an objective"),
            (
                "surrogate",
                "Build a surrogate table of a coefficient from a study",
            ),
        ],
    ),
    (
        "Projects",
        &[
            (
                "note",
                "Add or show a note or tags on a project, case or run",
            ),
            ("search", "Search projects, study cases and runs"),
            (
                "rollback",
                "Go back to the version replaced by the last update",
            ),
            ("plugins", "List the installed plugins and what they add"),
            (
                "apply-mesh-recipe",
                "Apply a plugin's mesh recipe to a case",
            ),
            ("record-actions", "Record a project's actions as a script"),
            (
                "replay-actions",
                "Replay an action script into a new project",
            ),
        ],
    ),
];

/// The codes that name a requirement or a test (`MSH-02`, `ORN-C-005`, `TOR-04-QSCqMYm`).
fn code_pattern() -> &'static str {
    r"(?:TOR-\d+-[A-Za-z0-9]+|ORN-C-\d+|(?:ARC|BAS|GEO|MSH|PHY|ADV|RUN|MON|PST|NUM|INT|PRJ|REL|UIX|VER|MIL|FAA)-\d+(?:\.\d+)?)"
}

/// `text` without requirement and test codes: a code (or several) in brackets, or leading a
/// sentence with its colon, goes with its punctuation.
pub fn without_codes(text: &str) -> String {
    let code = code_pattern();
    let group = format!(r"{code}(?:\s*[/,]\s*{code})*");
    let steps = [
        (format!(r"\s*\(\s*{group}\s*\)"), ""),
        (format!(r"\s*\(\s*{group}\s*[,;]\s*"), " ("),
        (format!(r"{group}\s*:\s*"), ""),
        (format!(r"{group}\.?\s*"), ""),
    ];
    let mut out = text.to_string();
    for (pattern, with) in steps {
        out = Regex::new(&pattern)
            .expect("a fixed pattern")
            .replace_all(&out, with)
            .into_owned();
    }
    // Tidy what the removals leave behind.
    for (pattern, with) in [
        (r"\.\s*\.", "."),
        (r"[ \t]{2,}", " "),
        (r"\s+\.", "."),
        (r"\(\s+", "("),
        (r"\s+\)", ")"),
    ] {
        out = Regex::new(pattern)
            .expect("a fixed pattern")
            .replace_all(&out, with)
            .into_owned();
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
        listing.push_str("More commands:\n");
        for (name, line) in &more {
            listing.push_str(&format!("  {name:<width$}{line}\n"));
        }
        listing.push('\n');
    }
    listing.push_str("Run `orion <command> --help` for the details of a command.");
    command.help_template(format!(
        "{{about-with-newline}}\n{{usage-heading}} {{usage}}\n\n{listing}\n\n{{all-args}}"
    ))
}

fn summary(name: &str) -> Option<&'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, entries)| entries.iter())
        .find(|(n, _)| *n == name)
        .map(|(_, line)| *line)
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
