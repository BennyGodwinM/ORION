//! `cargo run -p example-pack -- <command>`, from the repository root:
//! `check` (UIX-21, UIX-39), `release-check` (VER-20), `generate --orion <program>` and
//! `run --bashrc <etc/bashrc> --scratch <folder> [id...]` (VER-20.2). Exit 0 when clean, 1 when
//! there is a problem, 2 for a bad call or an unreadable pack.

use example_pack::{generate, run, Results, RESULTS};
use std::path::{Path, PathBuf};

const PACK: &str = "docs/examples/pack";
const GUIDES: &str = "docs/user-guide/src/39-example-guides.md";
const USAGE: &str =
    "Use: example-pack check | release-check | generate --orion <program> | guides | \
run --bashrc <etc/bashrc> --scratch <folder> [id...]";

fn fail(code: i32, text: &str) -> ! {
    eprintln!("Error: {text}");
    std::process::exit(code);
}

fn value_of(args: &[String], flag: &str) -> Option<String> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).cloned()
}

fn finish(problems: &[String]) -> ! {
    for p in problems {
        eprintln!("Error: {p}");
    }
    std::process::exit(i32::from(!problems.is_empty()));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pack = Path::new(PACK);
    let load = || example_pack::load(pack).unwrap_or_else(|e| fail(2, &e));
    match args.first().map(String::as_str) {
        Some("check") => {
            let csv = std::fs::read_to_string("crates/app/options.csv")
                .unwrap_or_else(|e| fail(2, &format!("could not read options.csv ({})", e.kind())));
            let examples = load();
            let problems = example_pack::check(
                &examples,
                &example_pack::option_flags(&csv),
                env!("CARGO_PKG_VERSION"),
            );
            eprintln!(
                "{} examples checked, {} problems.",
                examples.len(),
                problems.len()
            );
            finish(&problems);
        }
        Some("release-check") => {
            let results = example_pack::load_results(pack).unwrap_or_else(|e| fail(2, &e));
            let (listing, problems) = example_pack::release_check(&load(), &results);
            print!("{listing}");
            if !problems.is_empty() {
                eprintln!("Release refused: run the failing examples again after the fix.");
            }
            finish(&problems);
        }
        Some("generate") => {
            let orion = value_of(&args, "--orion").unwrap_or_else(|| fail(2, USAGE));
            for spec in generate::specs() {
                generate::write_example(pack, &spec, Path::new(&orion))
                    .unwrap_or_else(|e| fail(1, &e));
                eprintln!("wrote {}", spec.id);
            }
            let manifests: Vec<_> = load().into_iter().map(|(_, m)| m).collect();
            std::fs::write(GUIDES, generate::guides(&manifests))
                .unwrap_or_else(|e| fail(1, &format!("could not write the guides ({})", e.kind())));
        }
        Some("guides") => {
            let manifests: Vec<_> = load().into_iter().map(|(_, m)| m).collect();
            std::fs::write(GUIDES, generate::guides(&manifests))
                .unwrap_or_else(|e| fail(1, &format!("could not write the guides ({})", e.kind())));
        }
        Some("run") => {
            let bashrc = value_of(&args, "--bashrc").unwrap_or_else(|| fail(2, USAGE));
            let scratch =
                PathBuf::from(value_of(&args, "--scratch").unwrap_or_else(|| fail(2, USAGE)));
            let only = &args[5.min(args.len())..];
            let mut results: Results =
                example_pack::load_results(pack).unwrap_or_else(|e| fail(2, &e));
            let mut problems = Vec::new();
            for (dir, m) in load() {
                if !only.is_empty() && !only.contains(&m.id) {
                    continue;
                }
                match run::run_example(&dir, &m, &bashrc, "v2406", &scratch) {
                    Ok(r) => {
                        println!(
                            "{}: value {} in {} s: {}",
                            r.id,
                            r.value,
                            r.seconds,
                            if r.passed { "passed" } else { "FAILED" }
                        );
                        results.results.retain(|old| old.id != r.id);
                        results.results.push(r);
                    }
                    Err(e) => {
                        results.results.retain(|old| old.id != m.id);
                        problems.push(format!("{}: {e}", m.id));
                        println!("{}: FAILED", m.id);
                    }
                }
                results.results.sort_by(|a, b| a.id.cmp(&b.id));
                let text = toml::to_string(&results).unwrap_or_else(|e| fail(1, &e.to_string()));
                std::fs::write(pack.join(RESULTS), text).unwrap_or_else(|e| {
                    fail(1, &format!("could not write the results ({})", e.kind()))
                });
            }
            finish(&problems);
        }
        _ => fail(2, USAGE),
    }
}
