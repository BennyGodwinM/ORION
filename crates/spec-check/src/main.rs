//! `cargo run -p spec-check [FILE]`: checks the requirements specification (VER-11). Prints one
//! line per problem to stdout and exits 1 if there is any, 0 when the document is clean, 2 when
//! the file cannot be read.

fn main() {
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
