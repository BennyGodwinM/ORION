//! Shared by the source-scanning tests (UIX-14 sentence length, UIX-29 brand scan): every
//! shipped `.rs` file of every crate, its non-test part, and its string literals.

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
pub fn shipped_source(path: &Path) -> String {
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

/// The text of every string literal in `source`, with the line it starts on. Comments,
/// character literals and lifetimes are skipped; byte strings are not text the user reads.
pub fn string_literals(source: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let n = chars.len();
    while i < n {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < n && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < n && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
        } else if c == '\'' {
            // A char literal ('x', '\n', '\u{..}') or a lifetime ('a).
            if chars.get(i + 1) == Some(&'\\') {
                i += 2;
                while i < n && chars[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if chars.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
        } else if c == 'r'
            && (chars.get(i + 1) == Some(&'"') || chars.get(i + 1) == Some(&'#'))
            && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_'))
        {
            // A raw string: r"..." or r#"..."#.
            let mut j = i + 1;
            let mut hashes = 0;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) != Some(&'"') {
                i += 1;
                continue;
            }
            let start_line = line;
            j += 1;
            let mut text = String::new();
            while j < n {
                if chars[j] == '"' && (0..hashes).all(|k| chars.get(j + 1 + k) == Some(&'#')) {
                    break;
                }
                if chars[j] == '\n' {
                    line += 1;
                }
                text.push(chars[j]);
                j += 1;
            }
            out.push((start_line, text));
            i = j + 1 + hashes;
        } else if c == '"' {
            let byte = i > 0 && chars[i - 1] == 'b';
            let start_line = line;
            let mut j = i + 1;
            let mut text = String::new();
            while j < n && chars[j] != '"' {
                if chars[j] == '\\' {
                    match chars.get(j + 1) {
                        Some('\n') => {
                            // A line continuation: the newline and the next line's indent go.
                            line += 1;
                            j += 2;
                            while j < n && chars[j].is_whitespace() {
                                if chars[j] == '\n' {
                                    line += 1;
                                }
                                j += 1;
                            }
                            continue;
                        }
                        Some('n') => text.push('\n'),
                        Some('t') => text.push('\t'),
                        Some(other) => text.push(*other),
                        None => {}
                    }
                    j += 2;
                    continue;
                }
                if chars[j] == '\n' {
                    line += 1;
                }
                text.push(chars[j]);
                j += 1;
            }
            if !byte {
                out.push((start_line, text));
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

pub fn shipped_files() -> Vec<PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            rust_files(&src, &mut files);
        }
    }
    files.retain(|path| {
        !(path
            .file_name()
            .is_some_and(|n| n == "tests.rs" || n.to_string_lossy().ends_with("_tests.rs"))
            || path.components().any(|c| c.as_os_str() == "tests"))
    });
    files.sort();
    files
}

/// UIX-41: every text in the language files, as `(file name, key, text)`. These are what the
/// application shows, so the scans of shipped text read them beside the literals.
pub fn language_texts() -> Vec<(String, String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui-text/lang/en");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let table: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        for (key, value) in table {
            out.push((file.clone(), key, value.as_str().unwrap().to_string()));
        }
    }
    out
}
