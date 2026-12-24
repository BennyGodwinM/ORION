//! VER-13: each release has written release notes (`CHANGELOG.md`) and a known-issues list
//! (`KNOWN-ISSUES.md`) before it is published. Both files have one `## [<version>]` section per
//! release (Keep a Changelog style) and an `## [Unreleased]` section for work since the last one.
//!
//! [`problems`] is the check the release workflow runs before it publishes a tag:
//! - for a release (`release = true`), both files must have a section for the version, the
//!   release notes heading must carry a date (not "UNDER DEVELOPMENT"), and each section must
//!   hold at least one `- ` entry (a release with no known issue writes `- None known.`);
//! - for a development build, a section for the version or an `[Unreleased]` section is enough,
//!   and it must hold at least one entry.

/// The sections of a Keep a Changelog file: the heading line (without `## `) and its entries
/// (the `- ` lines, continuation lines left out). A section ends at the next `## ` heading.
pub fn sections(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            out.push((heading.trim().to_string(), Vec::new()));
        } else if let Some(entry) = line.strip_prefix("- ") {
            if let Some((_, entries)) = out.last_mut() {
                entries.push(entry.trim().to_string());
            }
        }
    }
    out
}

/// The section of `text` whose heading starts with `[name]`.
fn section<'a>(all: &'a [(String, Vec<String>)], name: &str) -> Option<&'a (String, Vec<String>)> {
    let key = format!("[{name}]");
    all.iter().find(|(h, _)| h.starts_with(&key))
}

/// Problems that stop `version` from being published (`release`) or built (`!release`), given
/// the text of the release notes and of the known-issues list. Empty means the check passes.
pub fn problems(
    version: &str,
    release_notes: &str,
    known_issues: &str,
    release: bool,
) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in [
        ("CHANGELOG.md", release_notes),
        ("KNOWN-ISSUES.md", known_issues),
    ] {
        let all = sections(text);
        let chosen = match (section(&all, version), release) {
            (Some(s), _) => Some(s),
            (None, false) => section(&all, "Unreleased"),
            (None, true) => None,
        };
        let Some((heading, entries)) = chosen else {
            found.push(if release {
                format!("{file} has no '## [{version}]' section. Rename its [Unreleased] heading to the version before the release.")
            } else {
                format!("{file} has no '## [{version}]' or '## [Unreleased]' section. Add one.")
            });
            continue;
        };
        if entries.is_empty() {
            found.push(format!(
                "{file} section '{heading}' has no entry. List the changes or issues, or write '- None known.'"
            ));
        }
        if release && file == "CHANGELOG.md" && heading.contains("UNDER DEVELOPMENT") {
            found.push(format!(
                "{file} section '{heading}' is still marked UNDER DEVELOPMENT. Replace it with the release date."
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "# Changelog\n\n## [Unreleased]\n\n### Fixed\n- a fix\n\n## [0.2.0] — 2027-01-05\n- b\n\n## [0.1.0] — UNDER DEVELOPMENT\n- c\n";
    const ISSUES: &str =
        "# Known issues\n\n## [Unreleased]\n- one\n  more text\n\n## [0.2.0]\n- None known.\n";

    #[test]
    fn test_ver_13_a_released_version_with_both_documents_passes() {
        assert_eq!(problems("0.2.0", NOTES, ISSUES, true), Vec::<String>::new());
    }

    #[test]
    fn test_ver_13_a_release_without_a_known_issues_section_is_refused() {
        let p = problems("0.3.0", NOTES, ISSUES, true);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(
            p[0].starts_with("CHANGELOG.md has no '## [0.3.0]'"),
            "{p:?}"
        );
        assert!(
            p[1].starts_with("KNOWN-ISSUES.md has no '## [0.3.0]'"),
            "{p:?}"
        );
        // A development build may use the Unreleased sections.
        assert!(problems("0.3.0", NOTES, ISSUES, false).is_empty());
    }

    #[test]
    fn test_ver_13_an_undated_or_empty_section_is_refused() {
        let p = problems("0.1.0", NOTES, "## [0.1.0]\n\nnothing listed\n", true);
        assert!(p.iter().any(|m| m.contains("UNDER DEVELOPMENT")), "{p:?}");
        assert!(
            p.iter()
                .any(|m| m.starts_with("KNOWN-ISSUES.md section '[0.1.0]' has no entry")),
            "{p:?}"
        );
    }
}
