//! FAA-07: every version section of the release notes classifies its changes. A section has a
//! `### Result-affecting changes` part; each entry in it is either `None ...` or names the
//! functions it touches (`(functions: ...)`).

const HEADING: &str = "### Result-affecting changes";

/// The version sections of `text`: heading line and body, split at `## [` lines.
fn sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with("## [") {
            out.push((line.to_string(), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

/// The problems of one changelog text: a section with no classification, or an entry with no
/// function named.
pub fn problems(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (title, body) in sections(text) {
        // The heading is a line of its own (prose may quote it).
        let Some(at) = ["\n", ""]
            .iter()
            .find_map(|lead| body.find(&format!("{lead}{HEADING}\n")))
        else {
            found.push(format!("{title}: no '{HEADING}' section"));
            continue;
        };
        let part = &body[at..][body[at..].find(HEADING).unwrap() + HEADING.len()..];
        let part = part.split("\n### ").next().unwrap_or(part);
        let part = part.split("\n---").next().unwrap_or(part);
        // Entries are the `- ` lines with their continuation lines.
        let mut entries: Vec<String> = Vec::new();
        for line in part.lines() {
            if let Some(rest) = line.strip_prefix("- ") {
                entries.push(rest.to_string());
            } else if line.starts_with("  ") {
                if let Some(last) = entries.last_mut() {
                    last.push(' ');
                    last.push_str(line.trim());
                }
            }
        }
        if entries.is_empty() {
            found.push(format!(
                "{title}: the classification has no entry (write '- None found ...' or name the \
                 changes)"
            ));
        }
        for e in entries {
            if !e.starts_with("None") && !e.contains("(functions:") {
                found.push(format!("{title}: entry names no function: {e}"));
            }
        }
    }
    found
}

#[test]
fn test_faa_07_every_version_section_classifies_its_changes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md");
    let text = std::fs::read_to_string(path).expect("the changelog exists");
    let found = problems(&text);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// FAA-07: the check finds a missing classification and an entry with no function named.
#[test]
fn test_faa_07_check_finds_unclassified_sections_and_entries_without_functions() {
    let good = "## [1.0.0]\n\n### Added\n- x\n\n### Result-affecting changes\n- Wall \
                function fix (functions: force and moment integration)\n";
    assert!(problems(good).is_empty());
    let none = "## [1.0.0]\n### Result-affecting changes\n- None found in the changes above.\n";
    assert!(problems(none).is_empty());
    let missing = "## [1.0.0]\n\n### Added\n- x\n";
    assert_eq!(problems(missing).len(), 1);
    let unnamed = "## [1.0.0]\n### Result-affecting changes\n- Changed a coefficient\n";
    assert!(problems(unnamed)[0].contains("names no function"));
    let empty = "## [1.0.0]\n### Result-affecting changes\n\n### Added\n- x\n";
    assert!(problems(empty)[0].contains("no entry"));
}
