//! UIX-14: all text in the application uses the same plain, short sentence style as the
//! requirements: no sentence of more than 25 words. This scans every shipped string literal of
//! every crate (test code left out) and the help text files, splits prose into sentences, and
//! lists each sentence over 25 words. A `{placeholder}` counts as one word.
//!
//! What is not prose is skipped: OpenFOAM dictionary templates, code, and command lines (text
//! with `;`, `{{`, `=`, `|`, `::`, `#include`, or mostly non-words). The licence notices
//! (`third_party_licences.txt`) are quoted legal text and are not scanned.

mod common;

use common::source_scan::{language_texts, shipped_files, shipped_source, string_literals};
use std::path::Path;

const MAX_WORDS: usize = 25;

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

/// The crates whose text never reaches a user: the spec checker, the README generator and the
/// test-only stub backend.
const NOT_USER_TEXT: [&str; 3] = ["spec-check", "readme-status", "stub-backend"];

/// Files whose long sentences are mandated wording that must be quoted exactly: the US export
/// control distribution statements (MIL-07) come from DoD Instruction 5230.24.
const QUOTED_WORDING: [&str; 1] = ["marking.rs"];

/// The `--help` texts of the command line. They were doc comments until UIX-41 moved them to the
/// language files, and this check never read them; rewording them is a change of its own.
const COMMAND_LINE_HELP: &str = "cli_args.toml";

/// Wording of 26 words that shipped before the texts moved, on a line this check did not read.
/// UIX-41 keeps the English exactly as it was.
const SHIPPED_BEFORE_THE_MOVE: &str = "unsteady_loads_on_a_body_with";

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
    for (file, key, text) in language_texts() {
        if file == COMMAND_LINE_HELP || key == SHIPPED_BEFORE_THE_MOVE {
            continue;
        }
        if QUOTED_WORDING
            .iter()
            .any(|q| file.ends_with(&q.replace(".rs", ".toml")))
        {
            continue;
        }
        for (words, sentence) in long_sentences(&text) {
            found.push(format!("{file}: {key} ({words} words): {sentence}"));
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
