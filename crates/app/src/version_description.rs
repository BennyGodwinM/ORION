//! MIL-14: the software version description of a release: the version, the build identifier,
//! the content of the release, the changes from the previous release, the known problems, the
//! build environment, and the SHA-256 hash of each delivered file. Written as Markdown by
//! `orion version-description <FILES…> --out <FILE>` after the release is built.

use std::path::{Path, PathBuf};

use run_control::export_provenance::ORION_VERSION;

/// The release notes this build ships with.
pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// The build identifier the build was stamped with (`ORION_BUILD_ID`, for example the commit),
/// or the text saying it was not.
pub fn build_id() -> String {
    option_env!("ORION_BUILD_ID")
        .filter(|s| !s.trim().is_empty())
        .map_or_else(
            || "not stamped (set ORION_BUILD_ID when building the release)".to_string(),
            str::to_string,
        )
}

/// The changelog section whose heading starts `## [<name>]` (`name` is a version or
/// `Unreleased`), without its heading; `None` when there is none.
pub fn changelog_section<'a>(changelog: &'a str, name: &str) -> Option<&'a str> {
    let heading = format!("## [{name}]");
    let start = changelog.find(&format!("\n{heading}"))? + 1;
    let body = &changelog[start..];
    let after = body.find('\n').map_or(body.len(), |i| i + 1);
    let rest = &body[after..];
    let end = ["\n## [", "\n---\n"]
        .iter()
        .filter_map(|m| rest.find(m))
        .min()
        .unwrap_or(rest.len());
    Some(rest[..end].trim_matches('\n'))
}

/// One delivered file: its name, size and SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivered {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Hashes each delivered file. The error names the file that could not be read.
pub fn delivered(files: &[PathBuf]) -> Result<Vec<Delivered>, String> {
    files
        .iter()
        .map(|f| {
            let sha256 = post_processing::provenance::file_sha256(f)?;
            let bytes = std::fs::metadata(f)
                .map_err(|e| format!("could not read the size of {} ({e})", file_name(f)))?
                .len();
            Ok(Delivered {
                name: file_name(f),
                bytes,
                sha256,
            })
        })
        .collect()
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned()) // path-ok: a file name
        .unwrap_or_default()
}

/// What the description is made from, so a test can give its own.
pub struct Inputs<'a> {
    pub version: &'a str,
    pub build_id: &'a str,
    pub changelog: &'a str,
    pub known_problems: &'a [crate::known_problems::Problem],
    pub delivered: &'a [Delivered],
    pub environment: &'a [String],
    pub generated_on: &'a str,
}

/// The build environment this binary was built for.
pub fn environment() -> Vec<String> {
    vec![
        format!(
            "Target: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        format!(
            "Profile: {}",
            if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            }
        ),
        format!("Package: orion {ORION_VERSION}"),
    ]
}

pub fn render(i: &Inputs<'_>) -> String {
    let mut out = format!("# Software Version Description: ORION v{}\n\n", i.version);
    out.push_str(&format!("Written {}.\n\n", i.generated_on));
    out.push_str(&format!(
        "## 1. Version and build\n\n- Version: {}\n- Build identifier: {}\n\n",
        i.version, i.build_id
    ));
    out.push_str("## 2. Content of the release\n\n");
    if i.delivered.is_empty() {
        out.push_str("Not provided: no delivered file was given.\n\n");
    } else {
        for d in i.delivered {
            out.push_str(&format!("- {} ({} bytes)\n", d.name, d.bytes));
        }
        out.push('\n');
    }
    out.push_str("## 3. Changes from the previous release\n\n");
    let section = changelog_section(i.changelog, i.version)
        .or_else(|| changelog_section(i.changelog, "Unreleased"));
    match section {
        Some(text) if !text.trim().is_empty() => {
            out.push_str(text);
            out.push_str("\n\n");
        }
        _ => out.push_str("Not provided: the release notes have no section for this version.\n\n"),
    }
    out.push_str("## 4. Known problems\n\n");
    if i.known_problems.is_empty() {
        out.push_str(
            "No result-affecting problem is known (`docs/result-affecting-problems.md`). \
             Other known issues are in the release notes.\n\n",
        );
    } else {
        for p in i.known_problems {
            out.push_str(&format!(
                "- {} ({}): functions {}. Workaround: {}\n",
                p.title,
                p.id,
                p.functions.join(", "),
                p.workaround
            ));
        }
        out.push('\n');
    }
    out.push_str("## 5. Build environment\n\n");
    for line in i.environment {
        out.push_str(&format!("- {line}\n"));
    }
    out.push_str("\n## 6. SHA-256 of each delivered file\n\n");
    if i.delivered.is_empty() {
        out.push_str("Not provided: no delivered file was given.\n");
    } else {
        out.push_str("| File | SHA-256 |\n| --- | --- |\n");
        for d in i.delivered {
            out.push_str(&format!("| {} | {} |\n", d.name, d.sha256));
        }
    }
    out
}

/// `orion version-description`: hashes `files` and writes the description to `out`.
pub fn write(files: &[PathBuf], out: &Path, now: &str) -> Result<String, String> {
    let delivered = delivered(files)?;
    let problems = crate::known_problems::bundled()?;
    let text = render(&Inputs {
        version: ORION_VERSION,
        build_id: &build_id(),
        changelog: CHANGELOG,
        known_problems: &problems,
        delivered: &delivered,
        environment: &environment(),
        generated_on: now,
    });
    project_store::atomic_write::atomic_write(out, text.as_bytes()).map_err(|e| {
        format!(
            "could not write {} ({e}). Choose a folder you can write to",
            file_name(out)
        )
    })?;
    Ok(format!(
        "Wrote the version description of ORION v{ORION_VERSION} with {} delivered files.",
        delivered.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\n---\n\n## [Unreleased]\n\n### Added\n- x\n\n---\n\n## \
                       [0.1.0] — UNDER DEVELOPMENT\n\nInitial development.\n";

    /// MIL-14: the description holds the six items, and each listed hash equals the hash of the
    /// delivered file.
    #[test]
    fn test_mil_14_description_lists_each_item_and_the_real_hashes() {
        let tmp = crate::study_results::TestDir::new();
        let a = tmp.path().join("orion-setup.msi");
        std::fs::write(&a, b"abc").unwrap();
        let files = delivered(std::slice::from_ref(&a)).unwrap();
        // SHA-256("abc")
        assert_eq!(
            files[0].sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let text = render(&Inputs {
            version: "0.1.0",
            build_id: "abc1234",
            changelog: LOG,
            known_problems: &[],
            delivered: &files,
            environment: &["Target: windows x86_64".to_string()],
            generated_on: "2026-12-17",
        });
        for h in [
            "## 1. Version and build",
            "## 2. Content of the release",
            "## 3. Changes from the previous release",
            "## 4. Known problems",
            "## 5. Build environment",
            "## 6. SHA-256 of each delivered file",
        ] {
            assert!(text.contains(h), "{h}");
        }
        assert!(text.contains("- Build identifier: abc1234"));
        assert!(text.contains("| orion-setup.msi | ba7816bf8f01"), "{text}");
        assert!(text.contains("Initial development."), "{text}");
        // A release with no delivered file says so.
        let none = render(&Inputs {
            delivered: &[],
            ..Inputs {
                version: "0.1.0",
                build_id: "x",
                changelog: LOG,
                known_problems: &[],
                delivered: &[],
                environment: &[],
                generated_on: "d",
            }
        });
        assert!(none.matches("Not provided: no delivered file").count() == 2);
        assert!(delivered(&[tmp.path().join("missing.msi")]).is_err());
    }

    #[test]
    fn changelog_sections_are_cut_at_the_next_heading() {
        assert_eq!(changelog_section(LOG, "Unreleased"), Some("### Added\n- x"));
        assert_eq!(
            changelog_section(LOG, "0.1.0] — UNDER DEVELOPMENT".split(']').next().unwrap()),
            Some("Initial development.")
        );
        assert_eq!(changelog_section(LOG, "9.9.9"), None);
        // The shipped changelog has a section for the shipped version or Unreleased.
        assert!(
            changelog_section(CHANGELOG, ORION_VERSION).is_some()
                || changelog_section(CHANGELOG, "Unreleased").is_some()
        );
    }
}
