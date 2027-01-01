//! UIX-41.1: "a source scan finds 0 user-visible string literals outside the resource files".
//!
//! `uix_41_allow_list.txt` holds, per source file, how many such literals are still in the
//! code. A file may not gain one, and when it loses some its number is lowered, so the list
//! only shrinks. `UIX41_UPDATE=1 cargo test -p app --test uix_41_text_scan` rewrites it (new
//! literals still fail: move them to `crates/ui-text/lang/en` first).
//! `UIX41_LIST=<part of a path>` prints the literals of the files that match.

#[path = "common/text_scan.rs"]
mod text_scan;

use std::collections::BTreeMap;
use std::path::Path;

const ALLOW_LIST: &str = "tests/uix_41_allow_list.txt";

fn allow_list() -> BTreeMap<String, usize> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(ALLOW_LIST);
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (count, file) = l.split_once(' ').expect("`count path`");
            (file.to_string(), count.parse().expect("a count"))
        })
        .collect()
}

fn write_allow_list(counts: &BTreeMap<String, usize>) {
    let mut text = String::from(
        "# UIX-41.1: user-visible literals still in the code, per file under crates/.\n\
         # Written by the uix_41_text_scan test. It only shrinks.\n",
    );
    for (file, count) in counts {
        text.push_str(&format!("{count} {file}\n"));
    }
    std::fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join(ALLOW_LIST), text).unwrap();
}

#[test]
fn test_uix_41_1_user_visible_text_is_in_the_language_files() {
    let scanned = text_scan::scan_application();
    if let Ok(part) = std::env::var("UIX41_LIST") {
        for (file, found) in scanned.iter().filter(|(file, _)| file.contains(&part)) {
            for f in found {
                println!("{file}:{}:{}:{}:{:?}", f.line, f.start, f.end, f.value);
            }
        }
    }
    let allowed = allow_list();
    let counts: BTreeMap<String, usize> = scanned
        .iter()
        .filter(|(_, found)| !found.is_empty())
        .map(|(file, found)| (file.clone(), found.len()))
        .collect();
    let update = std::env::var_os("UIX41_UPDATE").is_some();
    let mut grown = Vec::new();
    for (file, found) in &scanned {
        let limit = allowed.get(file).copied().unwrap_or(0);
        if found.len() > limit && !(update && allowed.is_empty()) {
            let lines: Vec<String> = found
                .iter()
                .map(|f| format!("    {file}:{}: {:?}", f.line, f.value))
                .collect();
            grown.push(format!(
                "{file}: {} literals, {limit} allowed:\n{}",
                found.len(),
                lines.join("\n")
            ));
        }
    }
    assert!(
        grown.is_empty(),
        "text a user reads goes in crates/ui-text/lang/en (see docs/ui-text.md):\n{}",
        grown.join("\n")
    );
    if update {
        write_allow_list(&counts);
        return;
    }
    let shrunk: Vec<String> = allowed
        .iter()
        .filter(|(file, limit)| counts.get(*file).copied().unwrap_or(0) < **limit)
        .map(|(file, limit)| format!("{file}: {limit} allowed"))
        .collect();
    assert!(
        shrunk.is_empty(),
        "these files now have fewer literals; run with UIX41_UPDATE=1 to lower the list:\n{}",
        shrunk.join("\n")
    );
}

#[test]
fn test_uix_41_1_the_scan_finds_text_and_skips_the_rest() {
    let source = r##"
//! Module words are not text.
const HEADING: &str = "Pipe flow";
fn f(ui: &mut Ui, name: &str) {
    ui.label("cells");
    ui.heading(format!("Wrote {name} files"));
    let a = match name { "two words" | "more words" => "Mesh", _ => "p_rgh" };
    if name == "not text" || name.starts_with("also not text") {}
    tracing::warn!("a log line");
    let b = "FoamFile { version 2.0; }";
    // not-ui-text: the solver reads it.
    let c = "Gauss linear";
    let d = "Done. \
             Next";
    Command::new("wsl.exe").args(["-d", "some thing"]);
    // not-ui-text-block: names saved in the project.
    const NAMES: [&str; 2] = [
        "Base cell size",
        "Layer count",
    ];
    let e = "After the block";
}
#[cfg(test)]
mod tests { fn t() { let x = "test words"; } }
#[derive(Parser)]
struct Cli {
    /// Write the case
    /// and stop.
    #[arg(long)]
    out: bool,
}
"##;
    let values: Vec<String> = text_scan::scan(source)
        .0
        .into_iter()
        .map(|f| f.value)
        .collect();
    assert_eq!(
        values,
        [
            "Pipe flow",
            "cells",
            "Wrote {name} files",
            "Mesh",
            "Done. Next",
            "After the block",
            "Write the case and stop.",
        ]
    );
}
