//! Issue #151: no user-facing message in any crate embeds an absolute path. A path that reaches
//! a message is turned into a case-relative name (`post_processing::foam_files::case_relative`:
//! `constant/polyMesh/points`, `1000/p`) or a plain file name first, so shipped code never
//! formats a whole path into text. This scans the shipped (non-test) source of every crate for
//! the ways a path becomes text: `.display()`, `to_string_lossy`, and a `{:?}` / `{x:?}` of
//! something named like a path.
//!
//! A line that turns a path into text for a reason other than a message (a name used as a key, a
//! check on the raw text, a command argument) says so with a `// path-ok: <reason>` comment on
//! that line or the one above it. A `to_string_lossy` on a file *name* (`file_name()`,
//! `Component`) is a name, not a path, and needs no comment.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The shipped part of a source file: every line outside an item gated by `#[cfg(test)]` — a
/// `mod tests { .. }`, or a single test-only `fn`, `use` or `impl` anywhere in the file. A
/// `#[cfg(test)]` early in a file therefore hides only its own item, not the code after it.
/// The item ends at the first `}` line indented like the attribute (the source is rustfmt-ed),
/// or at its own `;` — braces inside strings and raw strings cannot end it early.
fn shipped_source(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut kept = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim() != "#[cfg(test)]" {
            kept.push(lines[i]);
            i += 1;
            continue;
        }
        let attribute_indent = indent(lines[i]);
        i += 1;
        // Further attributes, then the item's first line.
        while i < lines.len() && lines[i].trim_start().starts_with("#[") {
            i += 1;
        }
        let Some(first) = lines.get(i) else { break };
        let first = first.trim_end();
        i += 1;
        let item = first.trim_start();
        let is_module = item.starts_with("mod ")
            || item.starts_with("pub mod ")
            || (item.starts_with("pub(") && item.contains(") mod "));
        if is_module && first.ends_with('{') {
            // An inline test module runs to the end of the file: a `}` at column 0 can sit inside
            // a multi-line string, so the module's own closing brace cannot be found by looking.
            break;
        }
        if first.ends_with(';') || first.ends_with('}') || first.ends_with(',') {
            continue; // `mod tests;`, `use ...;`, `fn f() {}`, a struct field or match arm
        }
        while i < lines.len() {
            let line = lines[i];
            i += 1;
            if indent(line) == attribute_indent && line.trim_start().starts_with('}') {
                break;
            }
        }
    }
    kept.join("\n")
}

/// Whether a `{:?}` on line `n` formats something named like a path: the format string and the
/// arguments on the next two lines (a multi-line `format!` puts them there).
fn debug_formats_a_path(lines: &[&str], n: usize) -> bool {
    // A shell `${NAME:?}` (the exported `Allrun`) is not a Rust format.
    let line = without_shell_expansions(lines[n]);
    let line = line.as_str();
    if !(line.contains("{:?}") || line.contains(":?}")) {
        return false;
    }
    if line.contains(":?}") && !line.contains("{:?}") {
        // `{name:?}` names its own argument.
        return names_a_path(line);
    }
    let window = lines[n..lines.len().min(n + 3)].join(" ");
    names_a_path(&window)
}

/// `line` with every shell `${..}` expansion removed.
fn without_shell_expansions(line: &str) -> String {
    let mut kept = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("${") {
        let Some(len) = rest[start..].find('}') else {
            break;
        };
        kept.push_str(&rest[..start]);
        rest = &rest[start + len + 1..];
    }
    kept + rest
}

fn names_a_path(line: &str) -> bool {
    let lower = line.to_lowercase();
    ["path", "dir", "folder", "file"]
        .iter()
        .any(|w| lower.contains(w))
}

#[test]
fn test_issue_151_no_shipped_message_embeds_an_absolute_path() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    assert!(files.len() > 50, "the scan found the crates' sources");
    let mut offenders = Vec::new();
    for path in files {
        // Test-only files (a `tests.rs` module, a `tests/` folder) are not shipped.
        if path.file_name().is_some_and(|n| n == "tests.rs")
            || path.components().any(|c| c.as_os_str() == "tests")
        {
            continue;
        }
        let source = shipped_source(&path);
        let lines: Vec<&str> = source.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let previous = if n > 0 { lines[n - 1] } else { "" };
            let context = format!("{} {}", lines[n.saturating_sub(2)], previous);
            if line.contains("path-ok:") || previous.contains("path-ok:") {
                continue;
            }
            let as_text = line.contains(".display()")
                || (line.contains("to_string_lossy")
                    && !line.contains("file_name")
                    && !context.contains("file_name")
                    && !line.contains("Component::")
                    && !line.contains("as_os_str"))
                || debug_formats_a_path(&lines, n);
            if as_text {
                offenders.push(format!(
                    "{}:{}: {}",
                    path.strip_prefix(&crates).unwrap().display(),
                    n + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a user-facing message must name a file relative to the case or project (or just its \
         name), never a whole path. Name it with foam_files::case_relative or file_name(), or \
         mark a non-message use with `// path-ok: <reason>`:\n{}",
        offenders.join("\n")
    );
}

/// #173 review round 2: a `#[cfg(test)]` struct field hides only that field, not the shipped code
/// after it, and a gated `pub(crate) mod` block is recognised as a module.
#[test]
fn test_issue_151_gated_field_hides_only_itself() {
    let dir = std::env::temp_dir().join(format!("sf-guard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.rs");
    std::fs::write(
        &file,
        "struct S {\n    a: u32,\n    #[cfg(test)]\n    saves_queued: usize,\n    b: u32,\n}\n\nimpl S {\n    fn shipped(&self) -> String {\n        format!(\"after\")\n    }\n}\n",
    )
    .unwrap();
    let kept = shipped_source(&file);
    assert!(!kept.contains("saves_queued"), "{kept}");
    assert!(
        kept.contains("b: u32") && kept.contains("fn shipped"),
        "{kept}"
    );
    std::fs::write(
        &file,
        "fn before() {}\n#[cfg(test)]\npub(crate) mod helpers {\n    fn h() {}\n}\n",
    )
    .unwrap();
    let kept = shipped_source(&file);
    assert!(
        kept.contains("fn before") && !kept.contains("fn h"),
        "{kept}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// #173 review round 2: the scan really covers the shipped code at the end of `gui.rs` and
/// `widgets/core_count.rs`, past their first `#[cfg(test)]` items.
#[test]
fn test_issue_151_scan_reaches_the_end_of_gui_rs() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let gui = shipped_source(&app.join("gui.rs"));
    assert!(
        gui.contains("fn render_project_buttons_and_new_project_dialog"),
        "the scan stops before the end of gui.rs"
    );
    let full_lines = std::fs::read_to_string(app.join("gui.rs"))
        .unwrap()
        .lines()
        .count();
    assert!(
        gui.lines().count() * 10 >= full_lines * 9,
        "the scan keeps only {} of {full_lines} lines of gui.rs",
        gui.lines().count()
    );
    let core = std::fs::read_to_string(app.join("widgets/core_count.rs"))
        .unwrap()
        .replace("\r\n", "\n");
    let core_kept = shipped_source(&app.join("widgets/core_count.rs"));
    let last_shipped_fn = core
        .split("#[cfg(test)]\nmod")
        .next()
        .unwrap()
        .lines()
        .rfind(|l| l.trim_start().starts_with("pub fn ") || l.trim_start().starts_with("fn "))
        .map(str::trim)
        .unwrap()
        .to_string();
    assert!(
        core_kept.contains(&last_shipped_fn),
        "missing {last_shipped_fn}"
    );
}
