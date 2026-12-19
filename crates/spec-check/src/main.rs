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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("install-size") {
        install_size(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("dependency-scan") {
        dependency_scan(&args[1..]);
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
