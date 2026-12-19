//! UIX-27: rebindable keyboard shortcuts. Every command (the palette's registry plus Undo, Redo,
//! and the palette itself) has a shortcut the user can change; the bindings live in a plain text
//! file (`shortcuts.txt` beside the app state) and on Settings > Shortcuts, which edit the same
//! values. Two commands that share a shortcut are reported, never silently resolved.
//!
//! File format: one `Command name = Shortcut` line per command that differs from the default;
//! `#` starts a comment; `Command name = none` removes a shortcut. A line that cannot be used is
//! reported with its line number and the rest of the file still loads.

use crate::command_palette::{CommandId, COMMANDS};
use std::collections::BTreeMap;

/// The file the shortcuts are kept in, beside the app state.
pub const SHORTCUTS_FILE_NAME: &str = "shortcuts.txt";

/// The name the palette's own shortcut is stored under.
pub const PALETTE_NAME: &str = "Command Palette";
const PALETTE_DEFAULT: &str = "Ctrl+Shift+P";

/// BAS-05: the second Redo shortcut, kept while Redo has its default (Ctrl+Y).
pub const REDO_ALTERNATE: &str = "Ctrl+Shift+Z";

/// What a bound shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bound {
    /// Opens the command palette.
    Palette,
    Command(CommandId),
}

/// One row of the shortcut table: a command and the shortcut it has by default.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub name: &'static str,
    pub group: &'static str,
    pub action: Bound,
    pub default: Option<&'static str>,
}

/// Every command that can have a shortcut: the palette itself first, then the registry.
pub fn entries() -> Vec<Entry> {
    let mut v = vec![Entry {
        name: PALETTE_NAME,
        group: "Project",
        action: Bound::Palette,
        default: Some(PALETTE_DEFAULT),
    }];
    v.extend(COMMANDS.iter().map(|c| Entry {
        name: c.name,
        group: c.group,
        action: Bound::Command(c.id),
        default: c.shortcut,
    }));
    v
}

/// A key combination: Ctrl, Shift, and Alt, plus one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: egui::Key,
}

fn is_function_key(key: egui::Key) -> bool {
    use egui::Key::*;
    matches!(
        key,
        F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12
    )
}

/// The keys a shortcut may use: letters, digits, and F1 to F12 (so it can be typed, shown, and
/// read back on any keyboard layout).
fn allowed_key(key: egui::Key) -> bool {
    let name = key.name();
    is_function_key(key) || (name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()))
}

impl Shortcut {
    /// Reads "Ctrl+Shift+S", "F5", "alt + 1" (any case, spaces ignored). The error names the
    /// problem and the fix, ready to show next to the field.
    pub fn parse(text: &str) -> Result<Shortcut, String> {
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key: Option<egui::Key> = None;
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        if text.trim().is_empty() || parts.iter().any(|p| p.is_empty()) {
            return Err(
                "Type a shortcut such as Ctrl+Shift+K or F7, or 'none' for no shortcut."
                    .to_string(),
            );
        }
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                other => {
                    if key.is_some() {
                        return Err(format!(
                            "'{text}' has more than one key. Use Ctrl, Shift, or Alt plus a \
                             single key, for example Ctrl+Shift+K."
                        ));
                    }
                    let upper = other.to_ascii_uppercase();
                    match egui::Key::from_name(&upper).filter(|k| allowed_key(*k)) {
                        Some(k) => key = Some(k),
                        None => {
                            return Err(format!(
                                "'{part}' is not a key a shortcut can use. Use a letter, a \
                                 digit, or F1 to F12."
                            ))
                        }
                    }
                }
            }
        }
        let Some(key) = key else {
            return Err(
                "The shortcut needs a key as well as the modifier. Add a letter, a digit, or \
                 F1 to F12."
                    .to_string(),
            );
        };
        if !ctrl && !alt && !is_function_key(key) {
            return Err(
                "A shortcut with a plain letter or digit would fire while you type. Add Ctrl \
                 or Alt, or use a key from F1 to F12."
                    .to_string(),
            );
        }
        Ok(Shortcut {
            ctrl,
            shift,
            alt,
            key,
        })
    }

    /// Whether this frame's input event is exactly this shortcut.
    pub fn matches(&self, key: egui::Key, m: egui::Modifiers) -> bool {
        key == self.key
            && (m.ctrl || m.command) == self.ctrl
            && m.shift == self.shift
            && m.alt == self.alt
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.ctrl {
            write!(f, "Ctrl+")?;
        }
        if self.shift {
            write!(f, "Shift+")?;
        }
        if self.alt {
            write!(f, "Alt+")?;
        }
        write!(f, "{}", self.key.name())
    }
}

/// A line of the file that could not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineProblem {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for LineProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Line {}: {}", self.line, self.message)
    }
}

/// Commands that share one shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub shortcut: Shortcut,
    pub names: Vec<&'static str>,
}

/// The shortcut of every command: defaults, then what the user changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    /// Command name -> shortcut (`None`: unbound).
    bindings: BTreeMap<&'static str, Option<Shortcut>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            bindings: entries()
                .into_iter()
                .map(|e| {
                    let s = e
                        .default
                        .map(|d| Shortcut::parse(d).expect("default shortcut"));
                    (e.name, s)
                })
                .collect(),
        }
    }
}

impl Keymap {
    pub fn get(&self, name: &str) -> Option<Shortcut> {
        self.bindings.get(name).copied().flatten()
    }

    pub fn shortcut_of(&self, action: Bound) -> Option<Shortcut> {
        entries()
            .into_iter()
            .find(|e| e.action == action)
            .and_then(|e| self.get(e.name))
    }

    /// The shortcut as the menus and tooltips show it.
    pub fn display_of(&self, action: Bound) -> Option<String> {
        self.shortcut_of(action).map(|s| s.to_string())
    }

    pub fn set(&mut self, name: &str, shortcut: Option<Shortcut>) {
        if let Some(slot) = self.bindings.get_mut(name) {
            *slot = shortcut;
        }
    }

    pub fn reset(&mut self, name: &str) {
        if let Some(e) = entries().into_iter().find(|e| e.name == name) {
            let s = e.default.and_then(|d| Shortcut::parse(d).ok());
            self.set(name, s);
        }
    }

    /// Every shortcut that two or more commands share.
    pub fn conflicts(&self) -> Vec<Conflict> {
        let mut by: BTreeMap<Shortcut, Vec<&'static str>> = BTreeMap::new();
        for e in entries() {
            if let Some(s) = self.get(e.name) {
                by.entry(s).or_default().push(e.name);
            }
        }
        by.into_iter()
            .filter(|(_, names)| names.len() > 1)
            .map(|(shortcut, names)| Conflict { shortcut, names })
            .collect()
    }

    /// The other commands that already use `shortcut` (for the warning next to a field).
    pub fn others_using(&self, name: &str, shortcut: Shortcut) -> Vec<&'static str> {
        entries()
            .into_iter()
            .filter(|e| e.name != name && self.get(e.name) == Some(shortcut))
            .map(|e| e.name)
            .collect()
    }

    /// The commands whose shortcut was pressed in `input`, in table order. A shared shortcut
    /// runs only the first of its commands, so one key press never does two things.
    pub fn pressed(&self, input: &egui::InputState) -> Vec<Bound> {
        let mut fired: Vec<Bound> = Vec::new();
        let mut taken: Vec<Shortcut> = Vec::new();
        for e in entries() {
            let Some(s) = self.get(e.name) else { continue };
            if taken.contains(&s) {
                continue;
            }
            let hit = input.events.iter().any(|ev| {
                matches!(
                    ev,
                    egui::Event::Key { key, pressed: true, modifiers, .. }
                        if s.matches(*key, *modifiers)
                )
            });
            if hit {
                taken.push(s);
                fired.push(e.action);
            }
        }
        // BAS-05: Redo keeps Ctrl+Shift+Z as a second shortcut while it has its default (Ctrl+Y)
        // and no command has taken Ctrl+Shift+Z.
        let redo = Bound::Command(CommandId::Redo);
        let alternate = Shortcut::parse(REDO_ALTERNATE).expect("valid");
        let redo_default = entries()
            .into_iter()
            .find(|e| e.action == redo)
            .and_then(|e| e.default)
            .and_then(|d| Shortcut::parse(d).ok());
        if !fired.contains(&redo)
            && self.shortcut_of(redo) == redo_default
            && entries()
                .iter()
                .all(|e| self.get(e.name) != Some(alternate))
            && input.events.iter().any(|ev| {
                matches!(
                    ev,
                    egui::Event::Key { key, pressed: true, modifiers, .. }
                        if alternate.matches(*key, *modifiers)
                )
            })
        {
            fired.push(redo);
        }
        fired
    }

    /// The file's text: only what differs from the defaults, so a new default reaches users who
    /// never changed that command.
    pub fn to_text(&self) -> String {
        let defaults = Keymap::default();
        let mut out = String::from(
            "# ORION keyboard shortcuts (Settings > Shortcuts edits this file).\n\
             # One line per changed command:  Command name = Ctrl+Shift+K   (or: = none)\n",
        );
        for e in entries() {
            if self.get(e.name) != defaults.get(e.name) {
                let value = self
                    .get(e.name)
                    .map_or_else(|| "none".to_string(), |s| s.to_string());
                out.push_str(&format!("{} = {}\n", e.name, value));
            }
        }
        out
    }

    /// Reads a file's text over the defaults. Lines that cannot be used are returned with their
    /// numbers; every other line still applies.
    pub fn from_text(text: &str) -> (Keymap, Vec<LineProblem>) {
        let mut map = Keymap::default();
        let mut problems = Vec::new();
        let names: Vec<&'static str> = entries().iter().map(|e| e.name).collect();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let number = i + 1;
            let Some((name, value)) = line.split_once('=') else {
                problems.push(LineProblem {
                    line: number,
                    message: "expected 'Command name = Shortcut'. Add an = between the \
                              command and its shortcut."
                        .to_string(),
                });
                continue;
            };
            let name = name.trim();
            let Some(canonical) = names.iter().find(|n| n.eq_ignore_ascii_case(name)) else {
                problems.push(LineProblem {
                    line: number,
                    message: format!(
                        "'{name}' is not a command. Use a name from Settings > Shortcuts."
                    ),
                });
                continue;
            };
            let value = value.trim();
            if value.eq_ignore_ascii_case("none") {
                map.set(canonical, None);
                continue;
            }
            match Shortcut::parse(value) {
                Ok(s) => map.set(canonical, Some(s)),
                Err(message) => problems.push(LineProblem {
                    line: number,
                    message,
                }),
            }
        }
        (map, problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(text: &str) -> Shortcut {
        Shortcut::parse(text).unwrap()
    }

    #[test]
    fn test_uix_27_shortcuts_parse_and_print_back_the_same() {
        for text in [
            "Ctrl+S",
            "Ctrl+Shift+S",
            "F5",
            "Shift+F5",
            "Alt+1",
            "Ctrl+Alt+K",
        ] {
            assert_eq!(sc(text).to_string(), text);
        }
        assert_eq!(sc(" ctrl + shift + s "), sc("Ctrl+Shift+S"));
    }

    #[test]
    fn test_uix_27_unusable_shortcuts_name_the_problem_and_the_fix() {
        for bad in [
            "",
            "Ctrl+",
            "Ctrl",
            "K",
            "Shift+K",
            "Ctrl+K+L",
            "Ctrl+Pizza",
            "+",
        ] {
            let err = Shortcut::parse(bad).unwrap_err();
            assert!(err.contains("Ctrl") || err.contains("F1") || err.contains("shortcut"));
        }
    }

    #[test]
    fn test_uix_27_every_default_parses_and_has_no_conflict() {
        let map = Keymap::default();
        assert!(map.conflicts().is_empty(), "{:?}", map.conflicts());
        for e in entries() {
            assert_eq!(
                map.get(e.name).map(|s| s.to_string()).as_deref(),
                e.default,
                "{}",
                e.name
            );
        }
    }

    #[test]
    fn test_uix_27_a_rebound_command_survives_the_file_round_trip() {
        let mut map = Keymap::default();
        map.set("Save Project", Some(sc("Ctrl+Alt+S")));
        map.set("Run Solver", None);
        let (back, problems) = Keymap::from_text(&map.to_text());
        assert!(problems.is_empty());
        assert_eq!(back, map);
        assert_eq!(back.get("Save Project"), Some(sc("Ctrl+Alt+S")));
        assert_eq!(back.get("Run Solver"), None);
    }

    #[test]
    fn test_uix_27_twenty_rebound_commands_round_trip() {
        let mut map = Keymap::default();
        let names: Vec<&str> = entries().iter().map(|e| e.name).take(20).collect();
        for (i, name) in names.iter().enumerate() {
            map.set(
                name,
                Some(sc(&format!("Ctrl+Alt+{}", (b'A' + i as u8) as char))),
            );
        }
        let (back, problems) = Keymap::from_text(&map.to_text());
        assert!(problems.is_empty());
        assert_eq!(back, map);
        assert!(back.conflicts().is_empty());
    }

    #[test]
    fn test_uix_27_bad_lines_are_reported_by_number_and_the_rest_load() {
        let text = "# comment\nSave Project = Ctrl+Alt+S\nNo Such Command = F9\nRun Solver F9\n\
                    Stop Solver = Q\nExport Case… = F9 # keep\n";
        let (map, problems) = Keymap::from_text(text);
        let lines: Vec<usize> = problems.iter().map(|p| p.line).collect();
        assert_eq!(lines, vec![3, 4, 5]);
        assert!(problems[0].to_string().starts_with("Line 3:"));
        assert_eq!(map.get("Save Project"), Some(sc("Ctrl+Alt+S")));
        assert_eq!(map.get("Export Case…"), Some(sc("F9")));
        assert_eq!(map.get("Stop Solver"), Some(sc("Shift+F5")));
    }

    #[test]
    fn test_uix_27_ten_deliberate_conflicts_each_show_a_warning() {
        let mut map = Keymap::default();
        let pairs = [
            ("Open Project…", "Ctrl+Alt+1"),
            ("Export Case…", "Ctrl+Alt+2"),
            ("Settings…", "Ctrl+Alt+3"),
            ("Quit", "Ctrl+Alt+4"),
            ("Reset Layout", "Ctrl+Alt+5"),
            ("Layouts…", "Ctrl+Alt+6"),
            ("Compact Toolbar", "Ctrl+Alt+7"),
            ("About ORION", "Ctrl+Alt+8"),
            ("Generate Mesh", "Ctrl+Alt+9"),
            ("Check Mesh Only", "Ctrl+Alt+0"),
        ];
        for (name, text) in pairs {
            map.set(name, Some(sc(text)));
        }
        for (i, (name, text)) in pairs.iter().enumerate() {
            let other = if i == 0 {
                "Save Project"
            } else {
                pairs[i - 1].0
            };
            map.set(other, Some(sc(text)));
            let using = map.others_using(name, sc(text));
            assert_eq!(using, vec![other], "{name}");
            assert!(map.conflicts().iter().any(|c| c.names.contains(name)));
            map.set(other, Some(sc("Ctrl+Alt+Z")));
            map.set(other, None);
        }
    }

    #[test]
    fn test_uix_27_reset_returns_the_default() {
        let mut map = Keymap::default();
        map.set("Save Project", Some(sc("Ctrl+Alt+S")));
        map.reset("Save Project");
        assert_eq!(map, Keymap::default());
    }

    fn pressed(map: &Keymap, key: egui::Key, modifiers: egui::Modifiers) -> Vec<Bound> {
        let ctx = egui::Context::default();
        let mut hits = Vec::new();
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                ..Default::default()
            },
            |ctx| hits = ctx.input(|i| map.pressed(i)),
        );
        hits
    }

    #[test]
    fn test_uix_27_only_the_exact_modifiers_fire_a_command() {
        let map = Keymap::default();
        let save = Bound::Command(CommandId::Save);
        let save_as = Bound::Command(CommandId::SaveAs);
        assert_eq!(
            pressed(&map, egui::Key::S, egui::Modifiers::COMMAND),
            vec![save]
        );
        let both = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        assert_eq!(pressed(&map, egui::Key::S, both), vec![save_as]);
        assert!(pressed(&map, egui::Key::S, egui::Modifiers::NONE).is_empty());
    }

    #[test]
    fn test_uix_27_a_shared_shortcut_runs_only_the_first_command() {
        let mut map = Keymap::default();
        map.set("Run Solver", Some(sc("Ctrl+S")));
        let hits = pressed(&map, egui::Key::S, egui::Modifiers::COMMAND);
        assert_eq!(hits, vec![Bound::Command(CommandId::Save)]);
    }
}
