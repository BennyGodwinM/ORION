//! `cargo run -p spec-check [FILE]`: checks the requirements specification (VER-11). Prints one
//! line per problem to stdout and exits 1 if there is any, 0 when the document is clean, 2 when
//! the file cannot be read.

/// `qualification-kit [--results FILE] [--out FILE]` (FAA-09): writes the tool qualification kit.
fn qualification_kit(args: &[String]) -> ! {
    let mut results_path = None;
    let mut out_path = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--results" => results_path = it.next().cloned(),
            "--out" => out_path = it.next().cloned(),
            other => {
                eprintln!(
                    "Error: unknown argument '{other}'. Use: spec-check qualification-kit \
                     [--results <cargo test output>] [--out <file.md>]"
                );
                std::process::exit(2);
            }
        }
    }
    let read = |path: &str, what: &str| match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "Error: could not read the {what} ({}). Run from the repository root or check the path.",
                e.kind()
            );
            std::process::exit(1);
        }
    };
    let spec = read("docs/requirements-specification.md", "specification");
    let trace = read("docs/traceability-table.md", "traceability table");
    let tests = spec_check::qualification_kit::scan_tree(std::path::Path::new("crates"));
    let results = results_path
        .as_deref()
        .map(|p| spec_check::qualification_kit::parse_results(&read(p, "test results")));
    let problems = spec_check::qualification_kit::problems(&spec, &tests, results.as_ref());
    for p in &problems {
        eprintln!("Error: {p}");
    }
    let md = spec_check::qualification_kit::render(
        &spec,
        &trace,
        &tests,
        results.as_ref(),
        env!("CARGO_PKG_VERSION"),
    );
    match out_path {
        Some(path) => {
            if let Err(e) = std::fs::write(&path, md) {
                eprintln!(
                    "Error: could not write the kit ({}). Check that the folder of '{path}' exists.",
                    e.kind()
                );
                std::process::exit(1);
            }
            eprintln!("Wrote the tool qualification kit to {path}.");
        }
        None => print!("{md}"),
    }
    std::process::exit(if problems.is_empty() { 0 } else { 1 });
}

/// `install-size <folder>` (UIX-38): measures an installed ORION folder. The report goes to
/// stdout; exit 0 when the wiki, hover summaries, icons and fonts take at most 60 MB and the
/// whole folder is under 300 MB, 1 when it is over, 2 for a missing or unreadable folder.
fn install_size(args: &[String]) -> ! {
    let [dir] = args else {
        eprintln!("Error: give the installed folder. Use: spec-check install-size <folder>");
        std::process::exit(2);
    };
    match spec_check::install_size::measure(std::path::Path::new(dir)) {
        Ok(report) => {
            print!("{}", report.render());
            let problems = report.problems();
            for p in &problems {
                eprintln!("Error: {p}");
            }
            std::process::exit(if problems.is_empty() { 0 } else { 1 });
        }
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(2);
        }
    }
}

/// `dependency-scan <folder>` (ARC-01): scans an installed ORION folder (or the folder holding
/// the setup program) for Python, .NET, Java and Electron components. The report goes to stdout;
/// exit 0 when there are none, 1 when there are, 2 for a missing or unreadable folder.
fn dependency_scan(args: &[String]) -> ! {
    let [dir] = args else {
        eprintln!("Error: give the installed folder. Use: spec-check dependency-scan <folder>");
        std::process::exit(2);
    };
    match spec_check::dependency_scan::scan(std::path::Path::new(dir)) {
        Ok(report) => {
            print!("{}", report.render());
            if !report.findings.is_empty() {
                eprintln!(
                    "Error: the build ships {} Python, .NET, Java or Electron components (ARC-01). Remove them from the installer.",
                    report.findings.len()
                );
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("Error: {e}.");
            std::process::exit(2);
        }
    }
}

/// `p0-coverage` (VER-02): prints the P0 requirements that no test in `crates/` cites, one per
/// line. Exit 0 when there are none, 1 when there are, 2 when a file cannot be read.
fn p0_coverage() -> ! {
    let table = match std::fs::read_to_string("docs/traceability-table.md") {
        Ok(t) => t,
        Err(e) => {
            eprintln!(
                "Error: could not read the traceability table ({}). Run from the repository root.",
                e.kind()
            );
            std::process::exit(2);
        }
    };
    let p0 = spec_check::p0_coverage::p0_ids(&table);
    let tests = spec_check::p0_coverage::scan_tree(std::path::Path::new("crates"));
    let missing = spec_check::p0_coverage::uncovered(&p0, &tests);
    for id in &missing {
        println!("{id}");
    }
    eprintln!(
        "{} of {} P0 requirements have no test that cites them.",
        missing.len(),
        p0.len()
    );
    std::process::exit(i32::from(!missing.is_empty()));
}

/// `traceability [--out FILE] [--check]` (VER-12): the table from each requirement to its tests
/// and code modules, on stdout or in FILE. With `--check`, lists the Passing rows that lack a test
/// or a code module and exits 1 if there are any. Exit 1 when a file cannot be read or written,
/// 2 for a bad argument.
fn traceability(args: &[String]) -> ! {
    let usage = |what: String| -> ! {
        eprintln!("Error: {what}. Use: spec-check traceability [--out <file.md>] [--check]");
        std::process::exit(2);
    };
    let mut out_path = None;
    let mut check = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--out" => match it.next() {
                Some(path) => out_path = Some(path),
                None => usage("--out needs a file".to_string()),
            },
            "--check" => check = true,
            other => usage(format!("unknown argument '{other}'")),
        }
    }
    let cannot_read = |what: &str, e: std::io::Error| -> ! {
        eprintln!(
            "Error: could not read {what} ({}). Run from the repository root.",
            e.kind()
        );
        std::process::exit(1);
    };
    let table = std::fs::read_to_string("docs/traceability-table.md")
        .unwrap_or_else(|e| cannot_read("the traceability table", e));
    let files = spec_check::traceability::read_tree(std::path::Path::new("."))
        .unwrap_or_else(|e| cannot_read("the source files in crates/", e));
    let rows = spec_check::traceability::build(&table, &files);
    if let Some(path) = out_path {
        if let Err(e) = std::fs::write(path, spec_check::traceability::render(&rows)) {
            eprintln!(
                "Error: could not write the table ({}). Check that the folder of the --out file exists.",
                e.kind()
            );
            std::process::exit(1);
        }
        eprintln!("Wrote the requirement-to-test table ({} rows).", rows.len());
    } else if !check {
        print!("{}", spec_check::traceability::render(&rows));
    }
    let mut failed = false;
    if check {
        for r in rows.iter().filter(|r| r.is_passing()) {
            if let Some(gap) = r.gap() {
                println!("{}: {gap}", r.id);
                failed = true;
            }
        }
    }
    std::process::exit(i32::from(failed));
}

/// VER-13: `release-docs <version> [--release]` checks that the release notes and the
/// known-issues list both have a section for the version (see `spec_check::release_docs`).
fn release_docs(args: &[String]) -> ! {
    let release = args.iter().any(|a| a == "--release");
    let Some(version) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!(
            "Error: release-docs needs a version, for example 'release-docs 0.1.0 --release'."
        );
        std::process::exit(2);
    };
    let read = |file: &str| match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "Error: could not read {file} ({}). Run from the repository root.",
                e.kind()
            );
            std::process::exit(1);
        }
    };
    let found = spec_check::release_docs::problems(
        version.trim_start_matches('v'),
        &read("CHANGELOG.md"),
        &read("KNOWN-ISSUES.md"),
        release,
    );
    for p in &found {
        eprintln!("Error: {p}");
    }
    if found.is_empty() {
        eprintln!("Release notes and known issues are present for {version}.");
    }
    std::process::exit(i32::from(!found.is_empty()));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("traceability") {
        traceability(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("p0-coverage") {
        p0_coverage();
    }
    if args.first().map(String::as_str) == Some("install-size") {
        install_size(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("dependency-scan") {
        dependency_scan(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("release-docs") {
        release_docs(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("qualification-kit") {
        qualification_kit(&args[1..]);
    }
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "docs/requirements-specification.md".to_string());
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "Error: could not read the specification ({}). Run from the repository root or pass the file's path.",
                e.kind()
            );
            std::process::exit(2);
        }
    };
    let report = spec_check::check(&text);
    for problem in &report.problems {
        println!("{problem}");
    }
    eprintln!(
        "{} requirements checked, {} problems.",
        report.requirements.len(),
        report.problems.len()
    );
    std::process::exit(if report.problems.is_empty() { 0 } else { 1 });
}
