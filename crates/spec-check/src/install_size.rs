//! UIX-38 / ARC-02: the size script. Measures an installed ORION folder and checks that the
//! wiki, the hover summaries, the icons and the fonts together take at most 60 MB (UIX-38.1) and
//! that the whole folder is under 300 MB (UIX-38.2, ARC-02.1; OpenFOAM and WSL are not part of the
//! folder).
//!
//! A file is counted in the first group that matches, by its path inside the folder:
//!
//! | Group | Matches |
//! | --- | --- |
//! | wiki | anything under a folder named `wiki` |
//! | hover summaries | `glossary.csv`, anything under a folder named `hover` |
//! | icons | anything under a folder named `icons`, and `.ico` files |
//! | fonts | anything under a folder named `fonts`, and `.ttf`, `.otf`, `.woff`, `.woff2` files |
//!
//! 1 MB is 1,000,000 bytes (the stricter reading: the same bytes read as a smaller number of MiB).
//! Symbolic links are not followed, so a link cannot make a folder count twice.

use std::path::Path;

/// UIX-38.1: the most the wiki, hover summaries, icons and fonts may take together.
pub const GROUP_LIMIT_MB: u64 = 60;
/// UIX-38.2 / ARC-02.1: the whole install stays under this.
pub const TOTAL_LIMIT_MB: u64 = 300;
const MB: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Wiki,
    HoverSummaries,
    Icons,
    Fonts,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::Wiki,
        Group::HoverSummaries,
        Group::Icons,
        Group::Fonts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Wiki => "wiki",
            Group::HoverSummaries => "hover summaries",
            Group::Icons => "icons",
            Group::Fonts => "fonts",
        }
    }
}

/// The group a file belongs to, from its path inside the install folder (`/` or `\` separated),
/// or `None` for any other file.
pub fn classify(relative: &str) -> Option<Group> {
    let lower = relative.to_ascii_lowercase().replace('\\', "/");
    let mut parts: Vec<&str> = lower.split('/').filter(|p| !p.is_empty()).collect();
    let file = parts.pop()?;
    let in_folder = |name: &str| parts.contains(&name);
    let extension = file.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if in_folder("wiki") || in_folder("help") {
        Some(Group::Wiki)
    } else if file == "glossary.csv" || in_folder("hover") {
        Some(Group::HoverSummaries)
    } else if in_folder("icons") || extension == "ico" {
        Some(Group::Icons)
    } else if in_folder("fonts") || matches!(extension, "ttf" | "otf" | "woff" | "woff2") {
        Some(Group::Fonts)
    } else {
        None
    }
}

/// The measured sizes, in bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub files: u64,
    pub total: u64,
    /// Bytes per group, in the order of `Group::ALL`.
    pub groups: [u64; 4],
}

impl Report {
    /// Adds one file of `size` bytes at `relative`.
    pub fn add(&mut self, relative: &str, size: u64) {
        self.files += 1;
        self.total += size;
        if let Some(group) = classify(relative) {
            let i = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
            self.groups[i] += size;
        }
    }

    /// The bytes of the four groups together (UIX-38.1).
    pub fn group_total(&self) -> u64 {
        self.groups.iter().sum()
    }

    /// What is over its limit, one sentence naming the next step each; empty when the install
    /// is within both limits.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.group_total() > GROUP_LIMIT_MB * MB {
            out.push(format!(
                "The wiki, hover summaries, icons and fonts take {:.1} MB; the limit is \
                 {GROUP_LIMIT_MB} MB (UIX-38.1). Shrink the largest group in the table above.",
                mb(self.group_total())
            ));
        }
        if self.total >= TOTAL_LIMIT_MB * MB {
            out.push(format!(
                "The install is {:.1} MB; it must stay under {TOTAL_LIMIT_MB} MB (UIX-38.2). \
                 Remove the largest files or components from the installer.",
                mb(self.total)
            ));
        }
        out
    }

    /// The report as lines for stdout: one `name: size` line per group, then the totals and the
    /// verdict.
    pub fn render(&self) -> String {
        let mut s = String::new();
        for (g, bytes) in Group::ALL.iter().zip(self.groups) {
            s.push_str(&format!("{}: {:.2} MB\n", g.label(), mb(bytes)));
        }
        s.push_str(&format!(
            "wiki + hover summaries + icons + fonts: {:.2} MB (limit {GROUP_LIMIT_MB} MB)\n",
            mb(self.group_total())
        ));
        s.push_str(&format!(
            "whole install: {:.2} MB in {} files (limit under {TOTAL_LIMIT_MB} MB)\n",
            mb(self.total),
            self.files
        ));
        s.push_str(if self.problems().is_empty() {
            "result: pass\n"
        } else {
            "result: fail\n"
        });
        s
    }
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / MB as f64
}

/// Measures every file under `dir`. A folder that cannot be read is an error naming it and the
/// next step.
pub fn measure(dir: &Path) -> Result<Report, String> {
    let mut report = Report::default();
    walk(dir, dir, &mut report)?;
    Ok(report)
}

fn walk(root: &Path, dir: &Path, report: &mut Report) -> Result<(), String> {
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "the install folder".to_string())
    };
    let entries = std::fs::read_dir(dir).map_err(|e| {
        format!(
            "could not read the folder '{}' ({}). Check the path and that you may read it.",
            name(dir),
            e.kind()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            format!(
                "could not list the folder '{}' ({}). Check that nothing is changing it.",
                name(dir),
                e.kind()
            )
        })?;
        let kind = entry.file_type().map_err(|e| {
            format!(
                "could not read '{}' ({}). Check that you may read it.",
                name(&entry.path()),
                e.kind()
            )
        })?;
        let path = entry.path();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            walk(root, &path, report)?;
        } else if kind.is_file() {
            let size = entry
                .metadata()
                .map_err(|e| {
                    format!(
                        "could not read the size of '{}' ({}). Check that you may read it.",
                        name(&path),
                        e.kind()
                    )
                })?
                .len();
            let relative = path.strip_prefix(root).unwrap_or(&path);
            // path-ok: a path relative to the install folder, the key of the size table
            report.add(&relative.to_string_lossy(), size);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uix_38_files_are_grouped_by_path() {
        assert_eq!(classify("wiki/index.html"), Some(Group::Wiki));
        // UIX-19: the installer puts the wiki in {app}\help.
        assert_eq!(classify("help/terms/gci.html"), Some(Group::Wiki));
        assert_eq!(classify("Docs\\Wiki\\a\\b.css"), Some(Group::Wiki));
        assert_eq!(classify("data/glossary.csv"), Some(Group::HoverSummaries));
        assert_eq!(classify("hover/mesh.txt"), Some(Group::HoverSummaries));
        assert_eq!(classify("assets/icons/open.svg"), Some(Group::Icons));
        assert_eq!(classify("orion.ico"), Some(Group::Icons));
        assert_eq!(classify("fonts/Inter.bin"), Some(Group::Fonts));
        assert_eq!(classify("res/Mono.TTF"), Some(Group::Fonts));
        assert_eq!(classify("orion.exe"), None);
        assert_eq!(
            classify("wiki"),
            None,
            "a file named wiki is not the folder"
        );
    }

    /// ARC-02: an install of 300 MB or more is refused.
    #[test]
    fn test_uix_38_limits_are_60_mb_for_the_groups_and_under_300_mb_for_the_install() {
        let mut ok = Report::default();
        ok.add("wiki/a.html", 59 * MB);
        ok.add("fonts/a.ttf", MB);
        ok.add("orion.exe", 200 * MB);
        assert!(ok.problems().is_empty(), "{:?}", ok.problems());
        assert!(ok.render().ends_with("result: pass\n"));

        let mut groups_over = ok.clone();
        groups_over.add("icons/a.png", 1);
        let p = groups_over.problems();
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("UIX-38.1") && p[0].contains("Shrink"));

        let mut total_over = Report::default();
        total_over.add("orion.exe", 300 * MB);
        let p = total_over.problems();
        assert_eq!(p.len(), 1, "300 MB is not under 300 MB");
        assert!(p[0].contains("UIX-38.2"));
        total_over.total -= 1;
        assert!(total_over.problems().is_empty());
        assert!(total_over.render().ends_with("result: pass\n"));
    }

    #[test]
    fn test_uix_38_measures_the_files_of_a_real_folder() {
        let dir = std::env::temp_dir().join(format!("orion-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("wiki/pages")).unwrap();
        std::fs::create_dir_all(dir.join("icons")).unwrap();
        std::fs::write(dir.join("wiki/pages/a.html"), vec![0u8; 1000]).unwrap();
        std::fs::write(dir.join("icons/open.svg"), vec![0u8; 200]).unwrap();
        std::fs::write(dir.join("orion.exe"), vec![0u8; 5000]).unwrap();
        let report = measure(&dir).unwrap();
        assert_eq!(report.files, 3);
        assert_eq!(report.total, 6200);
        assert_eq!(report.groups, [1000, 0, 200, 0]);
        let text = report.render();
        assert!(text.contains("wiki: 0.00 MB"));
        assert!(text.contains("whole install: 0.01 MB in 3 files"));
        let _ = std::fs::remove_dir_all(&dir);
        let error = measure(&dir).unwrap_err();
        assert!(error.contains("Check the path"), "{error}");
        assert!(!error.contains(&*dir.to_string_lossy()), "no full path");
    }

    #[test]
    fn test_uix_38_the_repository_icons_fit() {
        // The one part of the install that exists today: the icon files of the brand assets.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let report = measure(&root).unwrap();
        assert!(report.group_total() > 0, "the icons are counted");
        assert!(report.problems().is_empty(), "{:?}", report.problems());
    }
}
