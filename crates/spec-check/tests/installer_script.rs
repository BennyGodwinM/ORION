//! VER-08, INT-20, MIL-15, ARC-01, MIL-14: static checks of the Windows installer definition
//! (`installer/orion.iss`) and of the workflow that builds it
//! (`.github/workflows/installer.yml`). The installer itself is built, installed, scanned and
//! uninstalled by that workflow on a Windows runner; these checks run everywhere.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel))
        .unwrap_or_else(|e| panic!("could not read {rel}: {e}"))
        .replace("\r\n", "\n")
}

fn iss() -> String {
    read("installer/orion.iss")
}

/// The `Key=Value` lines of one `[Section]`, comments dropped.
fn section(text: &str, name: &str) -> Vec<String> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            inside = line.eq_ignore_ascii_case(&header);
            continue;
        }
        if inside && !line.is_empty() && !line.starts_with(';') {
            out.push(line.to_string());
        }
    }
    out
}

fn setup_value(key: &str) -> Option<String> {
    section(&iss(), "Setup").into_iter().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case(key)
            .then(|| v.trim().to_string())
    })
}

/// The sentences of the About window's OpenFOAM notice, read from the GUI source so the two can
/// never drift apart.
fn about_notice_sentences() -> Vec<String> {
    let gui = read("crates/app/src/gui.rs");
    let start = gui
        .find("const ABOUT_OPENFOAM_NOTICE")
        .expect("ABOUT_OPENFOAM_NOTICE in gui.rs");
    let body = &gui[start..start + gui[start..].find("];").unwrap()];
    // Rust string continuation: a backslash at the end of a line drops the newline and the
    // next line's leading spaces.
    let mut joined = String::new();
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some(cut) = line.strip_suffix('\\') {
            joined.push_str(cut);
            if let Some(next) = lines.peek_mut() {
                *next = next.trim_start();
            }
        } else {
            joined.push_str(line);
            joined.push('\n');
        }
    }
    let after_eq = &joined[joined.find('=').unwrap()..];
    after_eq
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

#[test]
fn test_int_20_installer_shows_the_about_window_openfoam_notice() {
    assert_eq!(
        setup_value("InfoBeforeFile").as_deref(),
        Some("openfoam-notice.txt")
    );
    let raw = std::fs::read(root().join("installer/openfoam-notice.txt")).unwrap();
    assert!(
        raw.starts_with(&[0xEF, 0xBB, 0xBF]),
        "Inno Setup reads a text file without a UTF-8 byte-order mark as ANSI, which garbles ®"
    );
    let notice = String::from_utf8(raw[3..].to_vec())
        .unwrap()
        .replace("\r\n", "\n");
    let sentences = about_notice_sentences();
    assert_eq!(sentences.len(), 4, "{sentences:?}");
    for s in &sentences {
        assert!(notice.contains(s.as_str()), "installer notice lacks: {s}");
    }
    // The notice is also installed next to orion.exe.
    assert!(section(&iss(), "Files")
        .iter()
        .any(|l| l.contains("\"openfoam-notice.txt\"") && l.contains("DestDir: \"{app}\"")));
}

#[test]
fn test_mil_15_installer_needs_no_administrator_rights() {
    assert_eq!(setup_value("PrivilegesRequired").as_deref(), Some("lowest"));
    // {autopf} is %LOCALAPPDATA%\Programs for a per-user install.
    assert_eq!(
        setup_value("DefaultDirName").as_deref(),
        Some("{autopf}\\ORION")
    );
    let text = iss().to_ascii_lowercase();
    for forbidden in ["admin", "{commonappdata}", "{sys}", "{win}", "hklm"] {
        let uses = text
            .lines()
            .filter(|l| !l.trim_start().starts_with(';'))
            .any(|l| l.contains(forbidden) && !l.contains("privilegesrequired"));
        assert!(!uses, "installer/orion.iss uses {forbidden}");
    }
}

#[test]
fn test_ver_08_uninstaller_keeps_user_projects_and_settings() {
    let text = iss();
    for s in ["UninstallDelete", "UninstallRun"] {
        assert!(
            section(&text, s).is_empty(),
            "[{s}] could delete user data; the uninstaller must remove only installed files"
        );
    }
    let code = section(&text, "Code").join("\n").to_ascii_lowercase();
    assert!(!code.contains("deltree") && !code.contains("deletefile"));
    // Every installed file goes to the program folder, never to a user-data folder.
    for line in section(&text, "Files") {
        assert!(
            ["", "\\examples", "\\help"]
                .iter()
                .any(|sub| line.contains(&format!("DestDir: \"{{app}}{sub}\""))),
            "{line}"
        );
    }
}

#[test]
fn test_ver_08_installer_sources_icon_and_version_resolve() {
    let text = iss();
    let dir = root().join("installer");
    let icon = setup_value("SetupIconFile").unwrap();
    assert!(dir.join(icon.replace('\\', "/")).is_file(), "{icon}");
    assert_eq!(
        setup_value("UninstallDisplayIcon").as_deref(),
        Some("{app}\\orion.exe")
    );
    let files = section(&text, "Files");
    assert!(files
        .iter()
        .any(|l| l.starts_with("Source: \"{#SourceExe}\"")));
    for line in &files {
        let source = line
            .strip_prefix("Source: \"")
            .and_then(|r| r.split('"').next())
            .unwrap();
        // `{src}`: a file beside the setup program (the example pack), not in the repository.
        if source.starts_with("{#") || source.starts_with("{src}") {
            continue;
        }
        assert!(
            dir.join(source.replace('\\', "/")).is_file(),
            "installer source {source} does not exist"
        );
    }
    assert!(text.contains("#define SourceExe \"..\\target\\release\\orion.exe\""));
    // The version is never typed into the script: it comes from the build.
    assert_eq!(setup_value("AppVersion").as_deref(), Some("{#AppVersion}"));
    assert!(text.contains("#error Pass /DAppVersion"));
    // A fixed AppId: upgrades replace the old install instead of adding a second one.
    let app_id = setup_value("AppId").unwrap();
    assert_eq!(app_id.len(), 39, "{app_id}");
    assert!(app_id.starts_with("{{") && app_id.ends_with('}'));
    assert_eq!(
        setup_value("OutputBaseFilename").as_deref(),
        Some("orion-{#AppVersion}-setup")
    );
}

#[test]
fn test_installer_workflow_builds_scans_installs_and_uninstalls() {
    let wf = read(".github/workflows/installer.yml");
    for needle in [
        "runs-on: windows-latest",
        "cargo build --release",
        "/DAppVersion=",
        "installer\\orion.iss",
        // ARC-01 / ARC-02 on the installed folder.
        "spec-check -- dependency-scan",
        "spec-check -- install-size",
        // VER-08: silent per-user install, run, uninstall, user data kept.
        "/CURRENTUSER",
        "unins000.exe",
        "--version",
        // MIL-14: the release package holds the software version description.
        "version-description",
        "actions/upload-artifact",
    ] {
        assert!(wf.contains(needle), "installer.yml lacks {needle}");
    }
}

/// The project is released under the MIT licence: the file exists, every crate takes the
/// workspace `license`, and the installer installs the text next to orion.exe.
#[test]
fn test_the_mit_licence_file_is_declared_and_installed() {
    let licence = std::fs::read_to_string(root().join("LICENSE")).unwrap();
    assert!(
        licence.starts_with("MIT License"),
        "LICENSE is not the MIT text"
    );
    assert!(licence.contains("Permission is hereby granted, free of charge"));
    let workspace = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(workspace.contains("license = \"MIT\""));
    for entry in std::fs::read_dir(root().join("crates")).unwrap() {
        let manifest = entry.unwrap().path().join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        assert!(
            text.contains("license.workspace = true"),
            "{} does not take the workspace licence",
            manifest.display()
        );
    }
    assert!(section(&iss(), "Files")
        .iter()
        .any(|l| l.contains("\"..\\LICENSE\"") && l.contains("DestName: \"LICENSE.txt\"")));
}

/// UIX-21: the examples are an optional component read from a pack file beside the installer.
#[test]
fn test_uix_21_examples_are_an_optional_component_from_a_pack_file() {
    let text = iss();
    assert!(section(&text, "Components")
        .iter()
        .any(|l| l.contains("Name: \"examples\"") && !l.contains("fixed")));
    assert!(section(&text, "Files").iter().any(|l| {
        l.contains("{src}\\orion-examples-{#AppVersion}.7z")
            && l.contains("extractarchive")
            && l.contains("Components: examples")
    }));
    // Inno Setup 6.7 refuses extractarchive with the basic decoder.
    assert!(section(&text, "Setup")
        .iter()
        .any(|l| l.trim() == "ArchiveExtraction=enhanced/nopassword"));
    let wf = read(".github/workflows/installer.yml");
    for needle in [
        "example-pack -- check",
        "example-pack -- release-check",
        "orion-examples-",
    ] {
        assert!(wf.contains(needle), "installer.yml lacks {needle}");
    }
}

/// UIX-19: the installer puts the whole help wiki in `{app}\help`, and the workflow that builds
/// the installer builds the wiki first and checks that it was installed.
#[test]
fn test_uix_19_installer_ships_the_help_wiki() {
    let text = iss();
    assert!(text.contains("#define HelpDir \"..\\target\\help\""));
    assert!(section(&text, "Files").iter().any(|l| {
        l.starts_with("Source: \"{#HelpDir}\\*\"")
            && l.contains("DestDir: \"{app}\\help\"")
            && l.contains("recursesubdirs")
            && !l.contains("Components")
    }));
    let workflow = read(".github/workflows/installer.yml");
    let build = workflow
        .find("-p wiki -- build target\\help")
        .expect("the workflow builds the wiki");
    let compile = workflow.find("& $env:ISCC").expect("the workflow compiles");
    assert!(build < compile);
    assert!(workflow.contains("$dir\\help\\index.html"));
}

/// VER-13: every build checks that the release notes and the known-issues list have a section
/// for its version (a tag needs a dated section of its own), installs both next to orion.exe and
/// puts both in the update package and the release folder. The repository's own files pass the
/// development check for the workspace version.
#[test]
fn test_ver_13_release_notes_and_known_issues_ship_with_every_release() {
    let wf = read(".github/workflows/installer.yml");
    for needle in [
        "spec-check -- release-docs",
        "'--release'",
        "Copy-Item KNOWN-ISSUES.md \"$pkg\\KNOWN-ISSUES.md\"",
        "ORION-$v-release-notes.md",
        "ORION-$v-known-issues.md",
        "'KNOWN-ISSUES.md','unins000.exe'",
    ] {
        assert!(wf.contains(needle), "installer.yml lacks {needle}");
    }
    let files = section(&iss(), "Files");
    for name in ["RELEASE-NOTES.md", "KNOWN-ISSUES.md"] {
        assert!(
            files
                .iter()
                .any(|l| l.contains(&format!("DestName: \"{name}\""))),
            "orion.iss does not install {name}"
        );
    }
    let cargo = read("Cargo.toml");
    let version = cargo
        .lines()
        .find_map(|l| l.strip_prefix("version = \""))
        .and_then(|v| v.split('"').next())
        .expect("workspace version");
    let found = spec_check::release_docs::problems(
        version,
        &read("CHANGELOG.md"),
        &read("KNOWN-ISSUES.md"),
        false,
    );
    assert!(found.is_empty(), "{found:?}");
}
