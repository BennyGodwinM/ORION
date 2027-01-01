//! No requirement code or screen code in text a user reads: a parenthesised code such as
//! `(NUM-09)` or `(S-04)` in a shipped string literal (test code left out). Command-line help
//! is covered by `cli_help`, which strips codes from the doc comments clap shows.

mod common;

use common::source_scan::{language_texts, shipped_files, shipped_source, string_literals};

/// Parenthesised requirement and screen codes: `(S-04)`, `(NUM-09)`, `(MIL-11, ADV-27)`.
fn code_in_parentheses(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(open) = text[start..].find('(') {
        let open = start + open;
        let rest = &text[open + 1..];
        let inside: String = rest.chars().take_while(|c| *c != ')').collect();
        let is_code = |part: &str| {
            let part = part.trim();
            let (family, number) = match part.split_once('-') {
                Some(x) => x,
                None => return false,
            };
            let family_ok = (family == "S")
                || ((2..=4).contains(&family.len())
                    && family.chars().all(|c| c.is_ascii_uppercase()));
            family_ok
                && !number.is_empty()
                && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        };
        if rest.contains(')')
            && !inside.is_empty()
            && inside.split(['/', ',']).all(is_code)
            // `(SHA-256)`, `(UTF-8)` and the like are not codes.
            && !["SHA-", "UTF-", "ISO-", "MD-", "CRC-", "LGPL-", "GPL-", "AGPL-"].iter().any(|p| inside.starts_with(p))
        {
            return Some(&text[open..open + 2 + inside.len()]);
        }
        start = open + 1;
        if start >= bytes.len() {
            break;
        }
    }
    None
}

#[test]
fn test_no_shipped_text_shows_a_requirement_or_screen_code() {
    let mut found = Vec::new();
    for path in shipped_files() {
        // Developer tools that ship in no build: their output names requirements on purpose.
        // Windows paths use backslashes: compare with forward slashes.
        let path_text = path.to_string_lossy().replace('\\', "/");
        if path_text.contains("/spec-check/") || path_text.contains("/readme-status/") {
            continue;
        }
        let source = shipped_source(&path);
        for (line, literal) in string_literals(&source) {
            if let Some(code) = code_in_parentheses(&literal) {
                found.push(format!("{}:{line}: {code}", path.display()));
            }
        }
    }
    for (file, key, text) in language_texts() {
        if let Some(code) = code_in_parentheses(&text) {
            found.push(format!("{file}: {key}: {code}"));
        }
    }
    assert!(
        found.is_empty(),
        "shipped text names a requirement or screen code; say what the screen is called instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn test_the_code_finder_finds_codes_and_only_codes() {
    assert_eq!(
        code_in_parentheses("on the Mesh Workspace (S-02)."),
        Some("(S-02)")
    );
    assert_eq!(
        code_in_parentheses("Numerical uncertainty (NUM-09)"),
        Some("(NUM-09)")
    );
    assert_eq!(
        code_in_parentheses("(MIL-11 / ADV-27)"),
        Some("(MIL-11 / ADV-27)")
    );
    assert_eq!(code_in_parentheses("the SHA-256 (SHA-256 of a file)"), None);
    assert_eq!(code_in_parentheses("a rate (m/s) and (k-epsilon)"), None);
}
