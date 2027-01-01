//! UIX-27: the application's settings as one list of named values, kept in two views that hold
//! the same values: Settings > All settings (a searchable screen) and `settings.txt` (one
//! `Name = value` line per setting, beside the app state). A change made in the screen is
//! written to the file, and a change made in the file shows in the screen the next time it is
//! opened or reloaded.
//!
//! Every setting has a name, a kind (a choice, on/off, or a number) and a default. A value is
//! stored in its canonical text (`on`, `Dark`, `60`), so the screen and the file cannot differ
//! by spelling. The run and view settings are the values Run & Monitor and Post-Processing
//! start with; the general ones (theme, unit, autosave, sound, compact toolbar) are the ones
//! Settings > General also edits.

use std::collections::BTreeMap;

use crate::screens::run_monitoring::{
    MAX_CONVERGENCE_WINDOW, MAX_MEMORY_CAP_GB, MAX_WALL_TIME_MINUTES, MIN_MEMORY_CAP_GB,
};

/// The settings file's name (beside the app state).
pub const SETTINGS_FILE_NAME: &str = "settings.txt";

/// What values a setting accepts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// One of these (matched in any case).
    Choice(&'static [&'static str]),
    /// `on` or `off` (`true`/`false`/`yes`/`no` are read too).
    Toggle,
    /// A whole number in this range.
    Whole(u32, u32),
    /// A number greater than 0.
    Positive,
    /// A number greater than 0, or `none`.
    PositiveOrNone,
    /// A number greater than 0 and at most this, or `none`.
    UpToOrNone(f64),
    /// A number in this range (both ends included), or `none`.
    RangeOrNone(f64, f64),
    /// One line of text; may be empty.
    Text,
}

#[derive(Clone, Copy, Debug)]
pub struct Def {
    pub name: &'static str,
    pub group: &'static str,
    pub kind: Kind,
    pub default: &'static str,
}

// not-ui-text: setting name saved in settings.txt
pub const THEME: &str = "Theme";
// not-ui-text: setting name saved in settings.txt
pub const DEFAULT_UNIT: &str = "Default unit for new projects";
// not-ui-text: setting name saved in settings.txt
pub const AUTOSAVE: &str = "Autosave interval (seconds)";
// not-ui-text: setting name saved in settings.txt
pub const SOUND: &str = "Play a sound with run notifications";
// not-ui-text: setting name saved in settings.txt
pub const COMPACT_TOOLBAR: &str = "Compact toolbar";
// not-ui-text: setting name saved in settings.txt
pub const DIVERGENCE_GUARD: &str = "Stop if the run diverges";
// not-ui-text: setting name saved in settings.txt
pub const DIVERGENCE_LIMIT: &str = "Residual limit";
// not-ui-text: setting name saved in settings.txt
pub const COURANT: &str = "Warn above Courant number";
// not-ui-text: setting name saved in settings.txt
pub const WALL_TIME: &str = "Wall-time limit (minutes)";
// not-ui-text: setting name saved in settings.txt
pub const MEMORY_CAP: &str = "Memory cap (GB)";
// not-ui-text: setting name saved in settings.txt
pub const STORAGE_LIMIT: &str = "Results storage limit (GB)";
// not-ui-text: setting name saved in settings.txt
pub const STOP_ON_QUANTITY: &str = "Stop on monitored quantity";
// not-ui-text: setting name saved in settings.txt
pub const QUANTITY: &str = "Monitored quantity";
// not-ui-text: setting name saved in settings.txt
pub const TOLERANCE: &str = "Convergence tolerance (%)";
// not-ui-text: setting name saved in settings.txt
pub const WINDOW: &str = "Convergence window (iterations)";
// not-ui-text: setting name saved in settings.txt
pub const RESIDUAL_KIND: &str = "Residual plot shows";
// not-ui-text: setting name saved in settings.txt
pub const PROBE_FIELD: &str = "Probe field";
// not-ui-text: setting name saved in settings.txt
pub const COLOUR_MAP: &str = "Colour map";
// not-ui-text: setting name saved in settings.txt
pub const COLOUR_RANGE: &str = "Colour range";
// not-ui-text: setting name saved in settings.txt
pub const CONTOUR_LEVELS: &str = "Contour levels";
/// INT-24: whether ORION may open a network connection (`network_policy`).
// not-ui-text: setting name saved in settings.txt
pub const NETWORK_MODE: &str = "Network access";
/// VER-22: where an update check looks (`update_check`).
// not-ui-text: setting name saved in settings.txt
pub const UPDATE_SOURCE: &str = "Update source";
/// VER-22: the folder, share or URL of the update source.
// not-ui-text: setting name saved in settings.txt
pub const UPDATE_LOCATION: &str = "Update location";
/// VER-24: which releases are offered.
// not-ui-text: setting name saved in settings.txt
pub const UPDATE_CHANNEL: &str = "Update channel";

// not-ui-text-block: setting names, groups and choices saved in settings.txt
/// Every setting, in the order the screen and the file list them.
pub const DEFS: [Def; 24] = [
    Def {
        name: THEME,
        group: "General",
        // ORION always draws dark: the one choice is kept so the file and the screen list it.
        kind: Kind::Choice(&["Dark"]),
        default: "Dark",
    },
    Def {
        name: DEFAULT_UNIT,
        group: "General",
        kind: Kind::Choice(&["mm", "cm", "m", "in", "ft"]),
        default: "mm",
    },
    Def {
        name: AUTOSAVE,
        group: "General",
        kind: Kind::Whole(1, 60),
        default: "60",
    },
    Def {
        name: SOUND,
        group: "General",
        kind: Kind::Toggle,
        default: "off",
    },
    Def {
        name: COMPACT_TOOLBAR,
        group: "General",
        kind: Kind::Toggle,
        default: "off",
    },
    Def {
        name: DIVERGENCE_GUARD,
        group: "Run & Monitor",
        kind: Kind::Toggle,
        default: "on",
    },
    Def {
        name: DIVERGENCE_LIMIT,
        group: "Run & Monitor",
        kind: Kind::Positive,
        default: "10",
    },
    Def {
        name: COURANT,
        group: "Run & Monitor",
        kind: Kind::Positive,
        default: "1",
    },
    Def {
        name: WALL_TIME,
        group: "Run & Monitor",
        kind: Kind::UpToOrNone(MAX_WALL_TIME_MINUTES),
        default: "none",
    },
    Def {
        name: MEMORY_CAP,
        group: "Run & Monitor",
        kind: Kind::RangeOrNone(MIN_MEMORY_CAP_GB, MAX_MEMORY_CAP_GB),
        default: "none",
    },
    Def {
        name: STORAGE_LIMIT,
        group: "Run & Monitor",
        kind: Kind::PositiveOrNone,
        default: "none",
    },
    Def {
        name: STOP_ON_QUANTITY,
        group: "Run & Monitor",
        kind: Kind::Toggle,
        default: "off",
    },
    Def {
        name: QUANTITY,
        group: "Run & Monitor",
        kind: Kind::Choice(&["Cl", "Cd", "Cm"]),
        default: "Cd",
    },
    Def {
        name: TOLERANCE,
        group: "Run & Monitor",
        kind: Kind::Positive,
        default: "0.1",
    },
    Def {
        name: WINDOW,
        group: "Run & Monitor",
        kind: Kind::Whole(1, MAX_CONVERGENCE_WINDOW),
        default: "100",
    },
    Def {
        name: RESIDUAL_KIND,
        group: "Run & Monitor",
        kind: Kind::Choice(&["Initial", "Final"]),
        default: "Initial",
    },
    Def {
        name: PROBE_FIELD,
        group: "Run & Monitor",
        kind: Kind::Choice(&["p", "U"]),
        default: "p",
    },
    Def {
        name: COLOUR_MAP,
        group: "Post-Processing",
        kind: Kind::Choice(&["Viridis", "Rainbow", "Cool to warm", "Grey", "Heat"]),
        default: "Viridis",
    },
    Def {
        name: COLOUR_RANGE,
        group: "Post-Processing",
        kind: Kind::Choice(&["Latest", "Automatic"]),
        default: "Latest",
    },
    Def {
        name: CONTOUR_LEVELS,
        group: "Post-Processing",
        kind: Kind::Whole(1, 50),
        default: "10",
    },
    Def {
        name: NETWORK_MODE,
        group: "General",
        kind: Kind::Choice(&["Open", "Approved hosts only", "No network"]),
        default: "Open",
    },
    Def {
        name: UPDATE_SOURCE,
        group: "Updates",
        kind: Kind::Choice(&["None", "Local folder", "URL"]),
        default: "None",
    },
    Def {
        name: UPDATE_LOCATION,
        group: "Updates",
        kind: Kind::Text,
        default: "",
    },
    Def {
        name: UPDATE_CHANNEL,
        group: "Updates",
        kind: Kind::Choice(&["Stable", "Preview"]),
        default: "Stable",
    },
];

pub fn def(name: &str) -> Option<&'static Def> {
    DEFS.iter()
        .find(|d| d.name.eq_ignore_ascii_case(name.trim()))
}

impl Kind {
    /// What the setting accepts, as a short phrase for the screen and for error messages.
    pub fn hint(self) -> String {
        match self {
            Kind::Choice(options) => options.join(", "),
            Kind::Toggle => ui_text::tr!("app_settings.on_or_off").to_string(),
            Kind::Whole(min, max) => {
                ui_text::tr!("app_settings.a_whole_number_from_to", min = min, max = max)
            }
            Kind::Positive => ui_text::tr!("app_settings.a_number_greater_than_0").to_string(),
            Kind::PositiveOrNone => {
                ui_text::tr!("app_settings.a_number_greater_than_0_or").to_string()
            }
            Kind::UpToOrNone(max) => {
                ui_text::tr!("app_settings.a_number_greater_than_0_and", max = max)
            }
            Kind::RangeOrNone(min, max) => ui_text::tr!(
                "app_settings.a_number_from_to_or_none",
                min = min,
                max = max
            ),
            Kind::Text => ui_text::tr!("app_settings.a_folder_a_network_share_or").to_string(),
        }
    }
}

fn positive(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|v| *v > 0.0 && v.is_finite())
}

/// `none` (or empty) as `none`; a positive number that `allowed` takes as typed.
fn or_none(text: &str, allowed: impl Fn(f64) -> bool) -> Option<String> {
    if text.eq_ignore_ascii_case("none") || text.is_empty() {
        return Some("none".to_string());
    }
    positive(text)
        .filter(|v| allowed(*v))
        .map(|_| text.to_string())
}

/// The canonical text of `text` for `def`, or what is wrong with it and the fix.
pub fn check(def: &Def, text: &str) -> Result<String, String> {
    let text = text.trim();
    let problem = || {
        ui_text::tr!(
            "app_settings.is_not_a_value_for_enter",
            text = text,
            def = def.name,
            hint = def.kind.hint()
        )
    };
    match def.kind {
        Kind::Choice(options) => options
            .iter()
            .find(|o| o.eq_ignore_ascii_case(text))
            .map(|o| (*o).to_string())
            .ok_or_else(problem),
        Kind::Toggle => match text.to_lowercase().as_str() {
            "on" | "true" | "yes" => Ok("on".to_string()),
            "off" | "false" | "no" => Ok("off".to_string()),
            _ => Err(problem()),
        },
        Kind::Whole(min, max) => text
            .parse::<u32>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .map(|n| n.to_string())
            .ok_or_else(problem),
        Kind::Positive => positive(text).map(|_| text.to_string()).ok_or_else(problem),
        Kind::Text if text.chars().any(char::is_control) => Err(problem()),
        Kind::Text => Ok(text.to_string()),
        Kind::PositiveOrNone => or_none(text, |_| true).ok_or_else(problem),
        Kind::UpToOrNone(max) => or_none(text, |v| v <= max).ok_or_else(problem),
        Kind::RangeOrNone(min, max) => {
            or_none(text, |v| (min..=max).contains(&v)).ok_or_else(problem)
        }
    }
}

/// One line of the file that could not be used, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineProblem {
    pub line: usize,
    pub problem: String,
}

impl std::fmt::Display for LineProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            ui_text::tr!(
                "app_settings.line",
                line = self.line,
                problem = self.problem
            )
        )
    }
}

/// The value of every setting, in canonical text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values(BTreeMap<&'static str, String>);

impl Default for Values {
    fn default() -> Self {
        Values(
            DEFS.iter()
                .map(|d| (d.name, d.default.to_string()))
                .collect(),
        )
    }
}

impl Values {
    pub fn get(&self, name: &str) -> &str {
        def(name)
            .and_then(|d| self.0.get(d.name))
            .map_or("", |s| s.as_str())
    }

    pub fn on(&self, name: &str) -> bool {
        self.get(name) == "on"
    }

    /// Sets a value, stored in its canonical text; a value that is not valid is refused.
    pub fn set(&mut self, name: &str, text: &str) -> Result<(), String> {
        let Some(d) = def(name) else {
            return Err(ui_text::tr!(
                "app_settings.there_is_no_setting_named",
                value = name.trim()
            ));
        };
        self.0.insert(d.name, check(d, text)?);
        Ok(())
    }

    pub fn set_default(&mut self, name: &str) {
        if let Some(d) = def(name) {
            self.0.insert(d.name, d.default.to_string());
        }
    }

    /// The file's text: a comment, then one `Name = value` line per setting.
    pub fn to_text(&self) -> String {
        let mut out = String::from(ui_text::tr!(
            "app_settings.orion_settings_one_name_value_line"
        ));
        let mut group = "";
        for d in &DEFS {
            if d.group != group {
                group = d.group;
                out.push_str(&format!("\n# {group}\n"));
            }
            out.push_str(&format!("{} = {}\n", d.name, self.0[d.name]));
        }
        out
    }

    /// Reads a file's text. A line that cannot be used is reported (with its number) and
    /// ignored; the setting keeps its default. A setting named twice keeps the last line.
    pub fn from_text(text: &str) -> (Values, Vec<LineProblem>) {
        let mut values = Values::default();
        let mut problems = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                problems.push(LineProblem {
                    line: i + 1,
                    problem: ui_text::tr!("app_settings.write_the_line_as_name_value").to_string(),
                });
                continue;
            };
            if let Err(problem) = values.set(name, value) {
                problems.push(LineProblem {
                    line: i + 1,
                    problem,
                });
            }
        }
        (values, problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uix_27_there_are_24_settings_with_valid_defaults() {
        assert_eq!(DEFS.len(), 24);
        for d in &DEFS {
            assert_eq!(check(d, d.default).as_deref(), Ok(d.default), "{}", d.name);
        }
        let mut names: Vec<_> = DEFS.iter().map(|d| d.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 24, "names are unique");
    }

    #[test]
    fn test_uix_27_the_file_and_the_values_round_trip_for_every_setting() {
        // Change each of the settings, write the file, read it back: the same values.
        let changed = [
            "Dark",
            "in",
            "5",
            "on",
            "on",
            "off",
            "25",
            "0.8",
            "30",
            "16",
            "200",
            "on",
            "Cl",
            "0.5",
            "250",
            "Final",
            "U",
            "Heat",
            "Automatic",
            "20",
            "No network",
            "URL",
            "http://updates.example/feed.json?a=b",
            "Preview",
        ];
        let mut values = Values::default();
        for (d, new) in DEFS.iter().zip(changed) {
            // The theme has one choice (Dark): there is nothing to change it to.
            if d.name != THEME {
                assert_ne!(values.get(d.name), new, "{} actually changes", d.name);
            }
            values.set(d.name, new).unwrap();
        }
        let (read, problems) = Values::from_text(&values.to_text());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(read, values);
    }

    #[test]
    fn test_uix_27_values_are_read_in_any_case_and_stored_canonically() {
        let mut v = Values::default();
        v.set("theme", " dark ").unwrap();
        v.set("compact toolbar", "TRUE").unwrap();
        v.set("Wall-time limit (minutes)", "").unwrap();
        assert_eq!(v.get(THEME), "Dark");
        assert!(v.on(COMPACT_TOOLBAR));
        assert_eq!(v.get(WALL_TIME), "none");
    }

    #[test]
    fn test_uix_27_a_bad_line_is_named_with_its_fix_and_the_rest_still_load() {
        let text = "Theme = Purple\nAutosave interval (seconds) = 30\nno equals\nNo such = 1\n\
                    Autosave interval (seconds) = 99\n";
        let (v, problems) = Values::from_text(text);
        assert_eq!(
            v.get(AUTOSAVE),
            "30",
            "the later bad line did not replace it"
        );
        assert_eq!(v.get(THEME), "Dark", "a refused value keeps the default");
        assert_eq!(problems.len(), 4);
        assert_eq!(problems[0].line, 1);
        assert!(problems[0].problem.contains("Dark"));
        assert!(problems[1].problem.contains("Name = value"));
        assert!(problems[2].problem.contains("no setting named"));
        assert!(problems[3].problem.contains("whole number from 1 to 60"));
    }
}
