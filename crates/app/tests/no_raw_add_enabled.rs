//! Issue #177: a disabled control must not be a Tab stop.
//!
//! egui 0.28 gives Tab focus to a disabled widget and then drops it, which ends the Tab walk
//! (see `widgets/skippable.rs`). Every place the app disables a control goes through that module,
//! so this fails if a raw way of disabling or making a widget inert (`add_enabled`,
//! `add_enabled_ui`, `begin_disabled`, `set_enabled`, `disable`, `interactive(false)`,
//! `enabled(false)`, the `Ui::add_enabled` form) appears anywhere else in the shipped code of the
//! app crate. A disabled input that is not a button (a `DragValue`, `Checkbox`, `ComboBox`,
//! `TextEdit`) is shown as its value in a disabled label (`add_disabled_label`), which has no
//! focus to trap; it is not drawn as a disabled widget.
//!
//! Test-only code is skipped, and only test-only code: an inline `#[cfg(test)] mod` and the files
//! of modules declared `#[cfg(test)] mod name;`. Nothing is skipped because of its file name.

use std::collections::HashSet;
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

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// The shipped part of a file: everything before its inline `#[cfg(test)] mod`.
fn shipped(text: &str) -> &str {
    match text.find("\n#[cfg(test)]\nmod ") {
        Some(i) => &text[..i],
        None => text,
    }
}

/// The files of modules a file declares as test-only (`#[cfg(test)]` then `mod name;`), where Rust
/// looks for them: `name.rs` or `name/mod.rs` beside the file, or in a folder named like it.
fn test_module_files(file: &Path, text: &str, out: &mut HashSet<PathBuf>) {
    let lines: Vec<&str> = text.lines().collect();
    let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
    let beside = file.parent().unwrap();
    let below = beside.join(&stem);
    for pair in lines.windows(2) {
        let declared = pair[1].trim();
        if pair[0].trim() == "#[cfg(test)]"
            && declared.starts_with("mod ")
            && declared.ends_with(';')
        {
            let name = declared[4..declared.len() - 1].trim();
            let is_root = matches!(stem.as_str(), "lib" | "main" | "mod");
            let dirs = if is_root {
                vec![beside.to_path_buf()]
            } else {
                vec![below.clone()]
            };
            for dir in dirs {
                out.insert(dir.join(format!("{name}.rs")));
                out.insert(dir.join(name).join("mod.rs"));
            }
        }
    }
}

const RAW: [&str; 11] = [
    ".add_enabled(",
    ".add_enabled_ui(",
    ".begin_disabled(",
    ".set_enabled(",
    ".disable()",
    "Ui::add_enabled",
    "Ui::add_enabled_ui",
    "Ui::disable",
    ".interactive(false)",
    ".enabled(false)",
    "add_enabled_ui(ui",
];

#[test]
fn test_issue_177_no_raw_add_enabled_outside_the_skippable_helpers() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 20, "the scan found the app's sources");
    let mut test_only = HashSet::new();
    for file in &files {
        test_module_files(file, &read(file), &mut test_only);
    }
    assert!(
        test_only.iter().any(|p| p.ends_with("gui/tests.rs")),
        "the scan knows gui/tests.rs is a test-only module: {test_only:?}"
    );
    let mut offenders = Vec::new();
    for path in files {
        // The helpers themselves, and the files of test-only modules.
        if path.file_name().is_some_and(|n| n == "skippable.rs") || test_only.contains(&path) {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = read(&path);
        for (n, line) in shipped(&text).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if RAW.iter().any(|raw| line.contains(raw)) {
                offenders.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a disabled control must go through widgets::skippable (add_enabled_skippable for a \
         button, add_disabled_label to show a disabled input's value, add_enabled_ui_behind_modal \
         for a group behind a modal) so it is not a Tab stop:\n{}",
        offenders.join("\n")
    );
}

/// The guard bites: each pattern it forbids is found in a line that uses it.
#[test]
fn test_issue_177_the_guard_patterns_match_what_they_forbid() {
    for line in [
        "ui.add_enabled(false, w);",
        "ui.add_enabled_ui(on, |ui| {});",
        "ui.begin_disabled(true);",
        "ui.set_enabled(false);",
        "ui.disable();",
        "egui::Ui::add_enabled(ui, false, w);",
        "TextEdit::singleline(&mut s).interactive(false)",
        "Foo::new().enabled(false)",
    ] {
        assert!(
            RAW.iter().any(|raw| line.contains(raw)),
            "{line} is not caught by the guard"
        );
    }
}
