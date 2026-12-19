//! UIX-14: all text in the application uses the same plain, short sentence style as the
//! requirements: no sentence of more than 25 words. This scans every shipped string literal of
//! every crate (test code left out) and the help text files, splits prose into sentences, and
//! lists each sentence over 25 words. A `{placeholder}` counts as one word.
//!
//! What is not prose is skipped: OpenFOAM dictionary templates, code, and command lines (text
//! with `;`, `{{`, `=`, `|`, `::`, `#include`, or mostly non-words). The licence notices
//! (`third_party_licences.txt`) are quoted legal text and are not scanned.

use std::path::{Path, PathBuf};

const MAX_WORDS: usize = 25;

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

/// The text of every string literal in `source`, with the line it starts on. Comments,
/// character literals and lifetimes are skipped; byte strings are not text the user reads.
fn string_literals(source: &str) -> Vec<(usize, String)> {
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

/// Whether `sentence` reads as prose (not a dictionary, code or a command line).
fn is_prose(sentence: &str) -> bool {
    const CODE: [&str; 9] = [";", "{{", "}}", "=", "|", "::", "#include", "->", "&&"];
    if CODE.iter().any(|c| sentence.contains(c)) {
        return false;
    }
    let words: Vec<&str> = sentence.split_whitespace().collect();
    let wordy = words
        .iter()
        .filter(|w| w.chars().any(|c| c.is_alphabetic()) && !w.contains('_'))
        .count();
    words.len() >= 4 && wordy * 10 >= words.len() * 8
}

/// The words of `sentence`; a `{placeholder}` (even with spaces inside) is one word.
fn word_count(sentence: &str) -> usize {
    let mut flattened = String::new();
    let mut depth = 0;
    for c in sentence.chars() {
        match c {
            '{' => {
                depth += 1;
                if depth == 1 {
                    flattened.push_str(" X ");
                }
            }
            '}' => depth = (depth as i32 - 1).max(0) as usize,
            _ if depth == 0 => flattened.push(c),
            _ => {}
        }
    }
    flattened
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphanumeric()))
        .count()
}

/// The sentences of `text` (split after `.`, `!`, `?` and at line breaks).
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut current = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (k, c) in chars.iter().enumerate() {
            current.push(*c);
            let ends =
                matches!(c, '.' | '!' | '?') && chars.get(k + 1).is_none_or(|n| n.is_whitespace());
            // "e.g." and decimals do not end a sentence.
            if ends && !current.ends_with("e.g.") && !current.ends_with("i.e.") {
                out.push(std::mem::take(&mut current));
            }
        }
        if !current.trim().is_empty() {
            out.push(current);
        }
    }
    out.into_iter().map(|s| s.trim().to_string()).collect()
}

fn long_sentences(text: &str) -> Vec<(usize, String)> {
    sentences(text)
        .into_iter()
        .filter(|s| is_prose(s))
        .map(|s| (word_count(&s), s))
        .filter(|(w, _)| *w > MAX_WORDS)
        .collect()
}

fn shipped_files() -> Vec<PathBuf> {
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

/// The crates whose text never reaches a user: the spec checker, the README generator and the
/// test-only stub backend.
const NOT_USER_TEXT: [&str; 3] = ["spec-check", "readme-status", "stub-backend"];

/// Files whose long sentences are mandated wording that must be quoted exactly: the US export
/// control distribution statements (MIL-07) come from DoD Instruction 5230.24.
const QUOTED_WORDING: [&str; 1] = ["marking.rs"];

fn all_long_sentences() -> Vec<String> {
    let mut found = Vec::new();
    for path in shipped_files() {
        if NOT_USER_TEXT
            .iter()
            .any(|c| path.components().any(|p| p.as_os_str() == *c))
        {
            continue;
        }
        if path
            .file_name()
            .is_some_and(|n| QUOTED_WORDING.iter().any(|q| n == *q))
        {
            continue;
        }
        let source = shipped_source(&path);
        for (line, literal) in string_literals(&source) {
            for (words, sentence) in long_sentences(&literal) {
                let file = path.components().rev().take(3).collect::<Vec<_>>();
                let file: Vec<String> = file
                    .iter()
                    .rev()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push(format!(
                    "{}:{line} ({words} words): {sentence}",
                    file.join("/")
                ));
            }
        }
    }
    let app = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["option_help.txt", "help_topics.txt"] {
        let text = std::fs::read_to_string(app.join(name)).unwrap();
        for (n, line) in text.lines().enumerate() {
            if line.starts_with('#') {
                continue;
            }
            // option_help.txt: "what: ..." parts; help_topics.txt: "keywords:" lines are a list.
            if line.starts_with("keywords:") || line.starts_with("module:") {
                continue;
            }
            for (words, sentence) in long_sentences(line) {
                found.push(format!("{name}:{} ({words} words): {sentence}", n + 1));
            }
        }
    }
    found
}

#[test]
fn test_uix_14_no_sentence_has_more_than_25_words() {
    let found = all_long_sentences();
    assert!(
        found.is_empty(),
        "{} sentences have more than {MAX_WORDS} words; split each into shorter ones:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn test_uix_14_the_scan_finds_long_sentences_and_skips_code() {
    let long = "This sentence keeps going and going with one word after another until it has \
                far more than twenty five words in it, which the scan must report as too long.";
    assert_eq!(long_sentences(long).len(), 1);
    assert!(long_sentences("Short one. Another short one.").is_empty());
    let dict = "FoamFile {{ version 2.0; format ascii; class dictionary; object controlDict; } \
                application simpleFoam; startFrom latestTime; stopAt endTime; endTime 1000;";
    assert!(long_sentences(dict).is_empty());
    assert_eq!(word_count("Could not open '{name}': {e:?} now - ok."), 7);
    let source =
        "let a = \"One. Two.\"; // \"not this\"\nlet b = r#\"raw \"text\"\"#; let c = '\"';\n";
    let lits: Vec<String> = string_literals(source)
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    assert_eq!(lits, ["One. Two.", "raw \"text\""]);
}
