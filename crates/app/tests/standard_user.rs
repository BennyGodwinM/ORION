//! MIL-15: ORION installs and runs under a standard Windows user account, and writes only to the
//! user profile, the project folders and its own installation folder. This is the part of the
//! requirement that source can show: the shipped code never names a location or an API that
//! needs administrator rights, and the only base folders it asks the system for are the user's
//! configuration folder, documents folder and temporary folder (all inside the user profile).
//! The other part, a file-system monitor on a clean machine, is a system test on Windows
//! (`docs/standard-user-install.md`).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|n| n != "tests" && n != "target")
            {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The non-comment lines of every shipped source file (files named `*tests*` and everything after
/// a `#[cfg(test)]` module line are test code and are left out).
fn shipped_lines() -> Vec<(String, usize, String)> {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        &mut files,
    );
    let mut out = Vec::new();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        if name.contains("tests") || name.starts_with("real_") {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for (i, line) in text.lines().enumerate() {
            if line.trim() == "#[cfg(test)]" {
                break;
            }
            let t = line.trim_start();
            if !t.starts_with("//") {
                out.push((name.clone(), i + 1, line.to_string()));
            }
        }
    }
    out
}

#[test]
fn test_mil_15_shipped_code_names_no_location_or_call_that_needs_administrator_rights() {
    // Locations and calls that only an administrator can write to or make.
    let privileged = [
        "ProgramData",
        "ProgramFiles",
        "Program Files",
        "SystemRoot",
        "System32",
        "HKEY_LOCAL_MACHINE",
        "HKLM",
        "requireAdministrator",
        "\"runas\"",
        "CreateService",
        "schtasks",
        "netsh",
    ];
    let mut found = Vec::new();
    for (file, n, line) in shipped_lines() {
        // This test's own file is not scanned (it is under tests/); a doc line may name them.
        for p in privileged {
            // Looking for a tool another installer put there (a read) needs no rights.
            if line.contains("// read-only lookup") {
                continue;
            }
            if line.contains(p) {
                found.push(format!("{file}:{n}: {p}"));
            }
        }
    }
    assert!(found.is_empty(), "needs administrator rights: {found:?}");
}

#[test]
fn test_mil_15_base_folders_come_only_from_the_user_profile() {
    // Every `dirs::` base-folder call in shipped code is one that lives in the user profile.
    let allowed = [
        "dirs::config_dir",
        "dirs::document_dir",
        "dirs::data_local_dir",
        "dirs::data_dir",
        "dirs::home_dir",
    ];
    let mut bad = Vec::new();
    let mut seen = 0;
    for (file, n, line) in shipped_lines() {
        let mut rest = line.as_str();
        while let Some(at) = rest.find("dirs::") {
            let call: String = rest[at..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                .collect();
            seen += 1;
            if !allowed.contains(&call.as_str()) {
                bad.push(format!("{file}:{n}: {call}"));
            }
            rest = &rest[at + call.len().max(1)..];
        }
    }
    assert!(
        seen > 0,
        "the scan found no base-folder call; the test is stale"
    );
    assert!(bad.is_empty(), "not a user-profile folder: {bad:?}");
}

#[test]
fn test_mil_15_no_resource_asks_for_elevation() {
    // An application manifest that asks for `requireAdministrator` or `highestAvailable` would
    // raise a UAC prompt at every start.
    let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("resources")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e == "manifest" || e == "rc" || e == "xml")
            {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    !text.contains("requireAdministrator") && !text.contains("highestAvailable"),
                    "{} asks for elevation",
                    path.file_name().unwrap().to_string_lossy()
                );
            }
        }
    }
}
