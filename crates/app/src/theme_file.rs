//! UIX-25: a theme as a text file. A theme file sets colours by named token, one per line:
//!
//! ```text
//! # ORION theme file
//! dark.paper = #0C0E12
//! light.accent = #1F5FD6
//! map.viridis.1 = #440154
//! ```
//!
//! Blank lines and lines starting with `#` are comments. A value is `#RRGGBB`. A token the file
//! leaves out keeps its built-in colour. The tokens are the colours of the dark theme (`dark.*`),
//! of the light theme (`light.*`), the colour of each failed-check set in the mesh viewport
//! (`failed_metric.1` to `.6`) and each stop of each colour map (`map.<name>.<n>`).
//!
//! `parse` reports every problem with its line number and never panics, whatever the bytes;
//! `ThemeFile::to_text` writes every token, so an exported file imports back to the same colours.
//! The active theme is per thread (the UI thread draws with it), so a test that activates a theme
//! cannot change the colours another test sees.

use crate::theme::{ColourMap, Mode, Rgb, Tokens, DARK, FAILED_METRIC_COLOURS, LIGHT};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

/// The theme file beside `settings.txt` in the ORION app-data folder.
pub const THEME_FILE_NAME: &str = "theme.txt";

/// One problem in a theme file: the 1-based line, and a message that names the fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Line {}: {}", self.line, self.message)
    }
}

type Get = Box<dyn Fn(&Tokens, &egui::Visuals) -> Rgb + Send + Sync>;
type SetTokens = Box<dyn Fn(&mut Tokens, Rgb) + Send + Sync>;
type SetVisuals = Box<dyn Fn(&mut egui::Visuals, Rgb) + Send + Sync>;

/// One colour of a theme mode: a field of `Tokens` or a colour of `egui::Visuals`.
struct ModeToken {
    name: String,
    get: Get,
    set_tokens: Option<SetTokens>,
    set_visuals: Option<SetVisuals>,
}

fn rgb_of(c: egui::Color32) -> Rgb {
    (c.r(), c.g(), c.b())
}

/// `c` with its red, green and blue replaced (its transparency stays).
fn with_rgb(c: egui::Color32, (r, g, b): Rgb) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(r, g, b, c.a())
}

fn widget_mut(v: &mut egui::Visuals, pick: usize) -> &mut egui::style::WidgetVisuals {
    match pick {
        0 => &mut v.widgets.noninteractive,
        1 => &mut v.widgets.inactive,
        2 => &mut v.widgets.hovered,
        3 => &mut v.widgets.active,
        _ => &mut v.widgets.open,
    }
}

fn mode_tokens() -> &'static [ModeToken] {
    static TOKENS: OnceLock<Vec<ModeToken>> = OnceLock::new();
    TOKENS.get_or_init(|| {
        let mut out: Vec<ModeToken> = Vec::new();
        macro_rules! field {
            ($name:expr, $f:ident) => {
                out.push(ModeToken {
                    name: $name.to_string(),
                    get: Box::new(|t, _| t.$f),
                    set_tokens: Some(Box::new(|t, c| t.$f = c)),
                    set_visuals: None,
                });
            };
        }
        field!("paper", paper);
        field!("fill", fill);
        field!("line", line);
        field!("mid", mid);
        field!("ink", ink);
        field!("accent", accent);
        field!("on_accent", on_accent);
        field!("control", control);
        field!("error", error);
        field!("warn", warn);
        field!("viewport.background", viewport_bg);
        field!("viewport.text", viewport_text);
        field!("mesh.surface", mesh_surface);
        field!("mesh.highlight", mesh_highlight);
        field!("cut_plane", cut_plane);
        field!("pick_marker", pick_marker);
        field!("vector_arrow", vector_arrow);
        field!("contour_line", contour_line);

        // The widget states: fill, quiet fill, border and text colour of each.
        for (state, pick) in [
            ("noninteractive", 0usize),
            ("inactive", 1),
            ("hovered", 2),
            ("active", 3),
            ("open", 4),
        ] {
            let w = move |v: &egui::Visuals| -> egui::style::WidgetVisuals {
                let ws = &v.widgets;
                match pick {
                    0 => ws.noninteractive,
                    1 => ws.inactive,
                    2 => ws.hovered,
                    3 => ws.active,
                    _ => ws.open,
                }
            };
            out.push(ModeToken {
                name: format!("widget.{state}.fill"),
                get: Box::new(move |_, v| rgb_of(w(v).bg_fill)),
                set_tokens: None,
                set_visuals: Some(Box::new(move |v, c| {
                    let x = widget_mut(v, pick);
                    x.bg_fill = with_rgb(x.bg_fill, c);
                })),
            });
            out.push(ModeToken {
                name: format!("widget.{state}.quiet_fill"),
                get: Box::new(move |_, v| rgb_of(w(v).weak_bg_fill)),
                set_tokens: None,
                set_visuals: Some(Box::new(move |v, c| {
                    let x = widget_mut(v, pick);
                    x.weak_bg_fill = with_rgb(x.weak_bg_fill, c);
                })),
            });
            out.push(ModeToken {
                name: format!("widget.{state}.border"),
                get: Box::new(move |_, v| rgb_of(w(v).bg_stroke.color)),
                set_tokens: None,
                set_visuals: Some(Box::new(move |v, c| {
                    let x = widget_mut(v, pick);
                    x.bg_stroke.color = with_rgb(x.bg_stroke.color, c);
                })),
            });
            out.push(ModeToken {
                name: format!("widget.{state}.text"),
                get: Box::new(move |_, v| rgb_of(w(v).fg_stroke.color)),
                set_tokens: None,
                set_visuals: Some(Box::new(move |v, c| {
                    let x = widget_mut(v, pick);
                    x.fg_stroke.color = with_rgb(x.fg_stroke.color, c);
                })),
            });
        }
        macro_rules! colour {
            ($name:expr, $get:expr, $set:expr) => {
                out.push(ModeToken {
                    name: $name.to_string(),
                    get: Box::new(|_, v| rgb_of($get(v))),
                    set_tokens: None,
                    set_visuals: Some(Box::new(|v, c| $set(v, c))),
                });
            };
        }
        colour!(
            "selection.fill",
            |v: &egui::Visuals| v.selection.bg_fill,
            |v: &mut egui::Visuals, c| v.selection.bg_fill = with_rgb(v.selection.bg_fill, c)
        );
        colour!(
            "selection.border",
            |v: &egui::Visuals| v.selection.stroke.color,
            |v: &mut egui::Visuals, c| v.selection.stroke.color =
                with_rgb(v.selection.stroke.color, c)
        );
        colour!(
            "link",
            |v: &egui::Visuals| v.hyperlink_color,
            |v: &mut egui::Visuals, c| v.hyperlink_color = with_rgb(v.hyperlink_color, c)
        );
        colour!(
            "faint_background",
            |v: &egui::Visuals| v.faint_bg_color,
            |v: &mut egui::Visuals, c| v.faint_bg_color = with_rgb(v.faint_bg_color, c)
        );
        colour!(
            "extreme_background",
            |v: &egui::Visuals| v.extreme_bg_color,
            |v: &mut egui::Visuals, c| v.extreme_bg_color = with_rgb(v.extreme_bg_color, c)
        );
        colour!(
            "code_background",
            |v: &egui::Visuals| v.code_bg_color,
            |v: &mut egui::Visuals, c| v.code_bg_color = with_rgb(v.code_bg_color, c)
        );
        colour!(
            "window.fill",
            |v: &egui::Visuals| v.window_fill,
            |v: &mut egui::Visuals, c| v.window_fill = with_rgb(v.window_fill, c)
        );
        colour!(
            "window.border",
            |v: &egui::Visuals| v.window_stroke.color,
            |v: &mut egui::Visuals, c| v.window_stroke.color = with_rgb(v.window_stroke.color, c)
        );
        colour!(
            "panel.fill",
            |v: &egui::Visuals| v.panel_fill,
            |v: &mut egui::Visuals, c| v.panel_fill = with_rgb(v.panel_fill, c)
        );
        colour!(
            "text_cursor",
            |v: &egui::Visuals| v.text_cursor.stroke.color,
            |v: &mut egui::Visuals, c| v.text_cursor.stroke.color =
                with_rgb(v.text_cursor.stroke.color, c)
        );
        out
    })
}

fn mode_prefix(mode: Mode) -> &'static str {
    match mode {
        Mode::Dark => "dark",
        Mode::Light => "light",
    }
}

fn map_name(map: ColourMap) -> &'static str {
    match map {
        ColourMap::Viridis => "viridis",
        ColourMap::Rainbow => "rainbow",
        ColourMap::CoolToWarm => "cool_to_warm",
        ColourMap::Grey => "grey",
        ColourMap::Heat => "heat",
    }
}

fn base_tokens(mode: Mode) -> Tokens {
    match mode {
        Mode::Dark => DARK,
        Mode::Light => LIGHT,
    }
}

/// Every token name, in the order a theme file lists them: the dark theme, the light theme, the
/// failed-check colours, then the colour map stops.
pub fn token_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut out = Vec::new();
        for mode in [Mode::Dark, Mode::Light] {
            for t in mode_tokens() {
                out.push(format!("{}.{}", mode_prefix(mode), t.name));
            }
        }
        for i in 1..=FAILED_METRIC_COLOURS.len() {
            out.push(format!("failed_metric.{i}"));
        }
        for map in ColourMap::ALL {
            for i in 1..=map.stops().len() {
                out.push(format!("map.{}.{i}", map_name(map)));
            }
        }
        out
    })
}

/// The built-in colour of every token.
fn defaults() -> &'static BTreeMap<String, Rgb> {
    static DEFAULTS: OnceLock<BTreeMap<String, Rgb>> = OnceLock::new();
    DEFAULTS.get_or_init(|| {
        let mut out = BTreeMap::new();
        for mode in [Mode::Dark, Mode::Light] {
            let tokens = base_tokens(mode);
            let visuals = crate::theme::egui_visuals(tokens, mode);
            for t in mode_tokens() {
                out.insert(
                    format!("{}.{}", mode_prefix(mode), t.name),
                    (t.get)(&tokens, &visuals),
                );
            }
        }
        for (i, c) in FAILED_METRIC_COLOURS.iter().enumerate() {
            out.insert(format!("failed_metric.{}", i + 1), *c);
        }
        for map in ColourMap::ALL {
            for (i, c) in map.stops().iter().enumerate() {
                out.insert(format!("map.{}.{}", map_name(map), i + 1), *c);
            }
        }
        out
    })
}

fn hex((r, g, b): Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn parse_hex(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some((part(0)?, part(2)?, part(4)?))
}

/// The nearest token name to `name`, if one is close enough to be what was meant.
fn suggestion(name: &str) -> Option<&'static str> {
    fn distance(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, cb) in b.iter().enumerate() {
                let cur = row[j + 1];
                row[j + 1] = (row[j + 1] + 1)
                    .min(row[j] + 1)
                    .min(prev + usize::from(ca != cb));
                prev = cur;
            }
        }
        row[b.len()]
    }
    let lower = name.to_lowercase();
    token_names()
        .iter()
        .map(|n| (distance(&lower, n), n.as_str()))
        .min()
        .filter(|(d, _)| *d <= 3)
        .map(|(_, n)| n)
}

/// A theme: the tokens a file sets (the rest keep their built-in colours).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeFile {
    pub values: BTreeMap<String, Rgb>,
}

/// Reads theme file bytes. Every problem is returned with its line number, so one pass shows
/// all of them; a file with a problem is not applied at all. Bytes that are not UTF-8 are a
/// problem on the line where they start. Never panics.
pub fn parse(bytes: &[u8]) -> Result<ThemeFile, Vec<Problem>> {
    let mut problems = Vec::new();
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        Err(e) => {
            let line = bytes[..e.valid_up_to()]
                .iter()
                .filter(|b| **b == b'\n')
                .count()
                + 1;
            problems.push(Problem {
                line,
                message: "the file is not UTF-8 text. Save it as plain UTF-8 text, then import \
                          it again."
                    .into(),
            });
            String::from_utf8_lossy(bytes).into_owned()
        }
    };
    let mut file = ThemeFile::default();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut bad = |message: String| {
            problems.push(Problem {
                line: line_no,
                message,
            })
        };
        let Some((name, value)) = line.split_once('=') else {
            bad(format!(
                "'{}' is not a colour line. Write 'token = #RRGGBB', or start the line with # \
                 to make it a comment.",
                shorten(line)
            ));
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        let known = defaults().contains_key(name);
        if name.is_empty() {
            bad("the token name is missing. Write 'token = #RRGGBB'.".into());
            continue;
        }
        if !known {
            bad(match suggestion(name) {
                Some(s) => format!(
                    "'{}' is not a token. Did you mean '{s}'? The token list is in Settings > \
                     Theme.",
                    shorten(name)
                ),
                None => format!(
                    "'{}' is not a token. Use a name from the token list in Settings > Theme.",
                    shorten(name)
                ),
            });
            continue;
        }
        let Some(colour) = parse_hex(value) else {
            bad(format!(
                "'{}' is not a colour for {name}. Write it as # and six hexadecimal digits, for \
                 example #1F5FD6.",
                shorten(value)
            ));
            continue;
        };
        if let Some(first) = seen.get(name) {
            bad(format!(
                "{name} is already set on line {first}. Delete one of the two lines."
            ));
            continue;
        }
        seen.insert(name.to_string(), line_no);
        file.values.insert(name.to_string(), colour);
    }
    if problems.is_empty() {
        Ok(file)
    } else {
        Err(problems)
    }
}

/// At most 24 characters of `text`, for a message.
fn shorten(text: &str) -> String {
    let mut s: String = text.chars().take(24).collect();
    if text.chars().count() > 24 {
        s.push('…');
    }
    s
}

impl ThemeFile {
    /// The colour of `name` in this theme: its own, else the built-in one.
    pub fn colour(&self, name: &str) -> Option<Rgb> {
        self.values
            .get(name)
            .or_else(|| defaults().get(name))
            .copied()
    }

    /// The colour `name` is drawn with in this theme. A token the file leaves out can still
    /// differ from its built-in colour: a widget colour follows the base tokens it is made from.
    pub fn effective(&self, name: &str) -> Option<Rgb> {
        for mode in [Mode::Dark, Mode::Light] {
            let Some(rest) = name
                .strip_prefix(mode_prefix(mode))
                .and_then(|r| r.strip_prefix('.'))
            else {
                continue;
            };
            let t = mode_tokens().iter().find(|t| t.name == rest)?;
            return Some((t.get)(&self.tokens(mode), &self.visuals(mode)));
        }
        self.colour(name)
    }

    /// The theme as a file that sets every token (a comment line says what it is).
    pub fn to_text(&self) -> String {
        let mut s = String::from(
            "# ORION theme file. One 'token = #RRGGBB' line per colour; a line starting with #\n\
             # is a comment; a token left out keeps its built-in colour.\n",
        );
        for name in token_names() {
            if let Some(c) = self.effective(name) {
                s.push_str(&format!("{name} = {}\n", hex(c)));
            }
        }
        s
    }

    /// The mode's tokens with this theme's colours.
    pub fn tokens(&self, mode: Mode) -> Tokens {
        let mut tokens = base_tokens(mode);
        for t in mode_tokens() {
            if let (Some(set), Some(c)) = (
                &t.set_tokens,
                self.values
                    .get(&format!("{}.{}", mode_prefix(mode), t.name)),
            ) {
                set(&mut tokens, *c);
            }
        }
        tokens
    }

    /// The mode's `egui` visuals with this theme's colours.
    pub fn visuals(&self, mode: Mode) -> egui::Visuals {
        let mut visuals = crate::theme::egui_visuals(self.tokens(mode), mode);
        for t in mode_tokens() {
            if let (Some(set), Some(c)) = (
                &t.set_visuals,
                self.values
                    .get(&format!("{}.{}", mode_prefix(mode), t.name)),
            ) {
                set(&mut visuals, *c);
            }
        }
        visuals
    }

    /// The colour of failed-check set `slot` (0-based, wrapping).
    pub fn failed_metric(&self, slot: usize) -> Rgb {
        let i = slot % FAILED_METRIC_COLOURS.len();
        self.colour(&format!("failed_metric.{}", i + 1))
            .unwrap_or(FAILED_METRIC_COLOURS[i])
    }

    /// The stops of a colour map with this theme's colours.
    pub fn stops(&self, map: ColourMap) -> Vec<Rgb> {
        map.stops()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                self.colour(&format!("map.{}.{}", map_name(map), i + 1))
                    .unwrap_or(*c)
            })
            .collect()
    }
}

/// What is drawn with now: per thread for the colours the UI thread reads, process-wide for the
/// colour map stops (volume rendering samples them on a worker thread).
struct Active {
    file: ThemeFile,
    dark: (Tokens, egui::Visuals),
    light: (Tokens, egui::Visuals),
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

type MapStops = Vec<(ColourMap, Vec<Rgb>)>;
static ACTIVE_MAPS: RwLock<Option<MapStops>> = RwLock::new(None);

/// Makes `file` the theme the UI thread draws with (`None` returns to the built-in colours).
/// The caller sets the visuals on its `egui::Context` with [`visuals`] afterwards.
pub fn activate(file: Option<ThemeFile>) {
    let maps = file
        .as_ref()
        .filter(|f| f.values.keys().any(|k| k.starts_with("map.")))
        .map(|f| ColourMap::ALL.iter().map(|m| (*m, f.stops(*m))).collect());
    if let Ok(mut guard) = ACTIVE_MAPS.write() {
        *guard = maps;
    }
    ACTIVE.with(|a| {
        *a.borrow_mut() = file.map(|file| Active {
            dark: (file.tokens(Mode::Dark), file.visuals(Mode::Dark)),
            light: (file.tokens(Mode::Light), file.visuals(Mode::Light)),
            file,
        });
    });
}

/// The theme in use on this thread, if a file is active.
pub fn active_file() -> Option<ThemeFile> {
    ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.file.clone()))
}

/// The tokens of `mode` in use.
pub fn tokens(mode: Mode) -> Tokens {
    ACTIVE.with(|a| match a.borrow().as_ref() {
        Some(active) => match mode {
            Mode::Dark => active.dark.0,
            Mode::Light => active.light.0,
        },
        None => base_tokens(mode),
    })
}

/// The `egui` visuals of `mode` in use.
pub fn visuals(mode: Mode) -> egui::Visuals {
    ACTIVE.with(|a| match a.borrow().as_ref() {
        Some(active) => match mode {
            Mode::Dark => active.dark.1.clone(),
            Mode::Light => active.light.1.clone(),
        },
        None => crate::theme::egui_visuals(base_tokens(mode), mode),
    })
}

/// The colour of failed-check set `slot` in use.
pub fn failed_metric_colour(slot: usize) -> Rgb {
    ACTIVE.with(|a| match a.borrow().as_ref() {
        Some(active) => active.file.failed_metric(slot),
        None => FAILED_METRIC_COLOURS[slot % FAILED_METRIC_COLOURS.len()],
    })
}

/// `use_stops(stops)` with the stops of `map` in use.
pub fn with_stops<R>(map: ColourMap, use_stops: impl FnOnce(&[Rgb]) -> R) -> R {
    if let Ok(guard) = ACTIVE_MAPS.read() {
        if let Some(maps) = guard.as_ref() {
            if let Some((_, stops)) = maps.iter().find(|(m, _)| *m == map) {
                return use_stops(stops);
            }
        }
    }
    use_stops(map.stops())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uix_25_the_application_has_at_least_100_named_tokens() {
        let names = token_names();
        assert!(names.len() >= 100, "{} tokens", names.len());
        let unique: std::collections::BTreeSet<&String> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "a token name is listed twice");
        for n in names {
            assert!(defaults().contains_key(n), "{n} has no built-in colour");
            assert!(
                n.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._".contains(c)),
                "{n} is not a plain lower-case name"
            );
        }
    }

    #[test]
    fn test_uix_25_a_file_that_sets_nothing_changes_nothing() {
        let none = ThemeFile::default();
        for mode in [Mode::Dark, Mode::Light] {
            assert_eq!(none.tokens(mode), base_tokens(mode));
            assert_eq!(
                none.visuals(mode),
                crate::theme::egui_visuals(base_tokens(mode), mode)
            );
        }
    }

    #[test]
    fn test_uix_25_an_exported_theme_imports_back_with_no_colour_difference() {
        // The built-in theme, and a theme with a colour changed in each place a token lives.
        let mut edited = ThemeFile::default();
        for (name, c) in [
            ("dark.paper", (1, 2, 3)),
            ("dark.widget.hovered.border", (4, 5, 6)),
            ("light.accent", (7, 8, 9)),
            ("light.window.border", (10, 11, 12)),
            ("failed_metric.3", (13, 14, 15)),
            ("map.heat.2", (16, 17, 18)),
        ] {
            edited.values.insert(name.to_string(), c);
        }
        for theme in [ThemeFile::default(), edited] {
            let text = theme.to_text();
            let back = parse(text.as_bytes()).expect("an exported theme imports");
            assert_eq!(
                back.values.len(),
                token_names().len(),
                "all tokens exported"
            );
            let mut differences = 0;
            for name in token_names() {
                if back.effective(name) != theme.effective(name) {
                    differences += 1;
                }
            }
            assert_eq!(differences, 0, "colour differences after the round trip");
            for mode in [Mode::Dark, Mode::Light] {
                assert_eq!(back.tokens(mode), theme.tokens(mode));
                assert_eq!(back.visuals(mode), theme.visuals(mode));
            }
        }
    }

    #[test]
    fn test_uix_25_a_file_that_changes_10_tokens_shows_all_10_changes() {
        let changes = [
            ("dark.paper", "dark.paper"),
            ("dark.accent", "dark.accent"),
            ("dark.error", "dark.error"),
            ("dark.viewport.background", "dark.viewport.background"),
            ("dark.widget.inactive.fill", "dark.widget.inactive.fill"),
            ("dark.widget.active.text", "dark.widget.active.text"),
            ("dark.link", "dark.link"),
            ("dark.selection.fill", "dark.selection.fill"),
            ("failed_metric.1", "failed_metric.1"),
            ("map.grey.1", "map.grey.1"),
        ];
        let mut text = String::new();
        for (i, (name, _)) in changes.iter().enumerate() {
            text.push_str(&format!("{name} = #0{i}0{i}0{i}\n"));
        }
        let file = parse(text.as_bytes()).unwrap();
        let tokens = file.tokens(Mode::Dark);
        let visuals = file.visuals(Mode::Dark);
        let want = |i: usize| {
            (
                (i * 17) as u8 & 0x0F,
                (i * 17) as u8 & 0x0F,
                (i * 17) as u8 & 0x0F,
            )
        };
        let _ = want;
        let colour = |i: usize| (i as u8, i as u8, i as u8);
        assert_eq!(tokens.paper, colour(0));
        assert_eq!(tokens.accent, colour(1));
        assert_eq!(tokens.error, colour(2));
        assert_eq!(tokens.viewport_bg, colour(3));
        assert_eq!(rgb_of(visuals.widgets.inactive.bg_fill), colour(4));
        assert_eq!(rgb_of(visuals.widgets.active.fg_stroke.color), colour(5));
        assert_eq!(rgb_of(visuals.hyperlink_color), colour(6));
        assert_eq!(rgb_of(visuals.selection.bg_fill), colour(7));
        assert_eq!(file.failed_metric(0), colour(8));
        assert_eq!(file.stops(ColourMap::Grey)[0], colour(9));
        // The light theme and the other colours are untouched.
        assert_eq!(file.tokens(Mode::Light), LIGHT);
        assert_eq!(file.stops(ColourMap::Grey)[1], (255, 255, 255));
    }

    #[test]
    fn test_uix_25_activating_a_theme_changes_what_the_ui_thread_reads() {
        let mut file = ThemeFile::default();
        file.values.insert("dark.accent".into(), (9, 9, 9));
        file.values.insert("failed_metric.1".into(), (8, 8, 8));
        activate(Some(file));
        assert_eq!(Mode::Dark.tokens().accent, (9, 9, 9));
        assert_eq!(
            crate::theme::tokens_for(&visuals(Mode::Dark)).accent,
            (9, 9, 9)
        );
        assert_eq!(failed_metric_colour(0), (8, 8, 8));
        assert_eq!(Mode::Light.tokens(), LIGHT);
        activate(None);
        assert_eq!(Mode::Dark.tokens(), DARK);
        assert_eq!(failed_metric_colour(0), FAILED_METRIC_COLOURS[0]);
    }

    /// The 20 invalid files: each is rejected with at least one problem that names a line, and
    /// reading any of them does not panic.
    #[test]
    fn test_uix_25_20_invalid_files_are_each_rejected_with_a_line_number() {
        let cases: [(&str, &[u8], usize); 20] = [
            ("no equals sign", b"dark.paper #112233\n", 1),
            ("empty name", b"# ok\n = #112233\n", 2),
            ("unknown token", b"dark.papr = #112233\n", 1),
            ("unknown token far off", b"x = #112233\n", 1),
            ("value missing", b"dark.paper =\n", 1),
            ("no hash", b"dark.paper = 112233\n", 1),
            ("too short", b"dark.paper = #123\n", 1),
            ("too long", b"dark.paper = #11223344\n", 1),
            ("not hex", b"dark.paper = #GG0000\n", 1),
            ("word colour", b"dark.paper = red\n", 1),
            ("rgb function", b"dark.paper = rgb(1,2,3)\n", 1),
            (
                "duplicate",
                b"dark.paper = #112233\ndark.paper = #445566\n",
                2,
            ),
            (
                "bad line after good",
                b"dark.ink = #FFFFFF\n\n\nlight.ink #000000\n",
                4,
            ),
            ("two equals", b"dark.paper = #112233 = #445566\n", 1),
            ("trailing text", b"dark.paper = #112233 # note\n", 1),
            (
                "non-ASCII digits",
                "dark.paper = #１１２２３３\n".as_bytes(),
                1,
            ),
            ("not UTF-8", b"# fine\ndark.paper = #11\xFF2233\n", 2),
            ("binary", &[0, 159, 146, 150], 1),
            ("sections are not a format", b"[dark]\npaper = #112233\n", 1),
            ("case of the name", b"Dark.Paper = #112233\n", 1),
        ];
        for (what, bytes, line) in cases {
            let problems = parse(bytes).expect_err(what);
            assert!(
                problems.iter().any(|p| p.line == line),
                "{what}: {problems:?} has no problem on line {line}"
            );
            for p in &problems {
                assert!(p.line >= 1);
                assert!(!p.message.is_empty());
                assert!(p.to_string().starts_with(&format!("Line {}:", p.line)));
            }
        }
        // A typo names the token it was probably meant to be.
        let problems = parse(b"dark.papr = #112233\n").unwrap_err();
        assert!(problems[0].message.contains("Did you mean 'dark.paper'"));
        // All problems come back in one pass.
        let problems = parse(b"a\nb\n").unwrap_err();
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn test_uix_25_comments_blank_lines_and_case_of_digits_are_accepted() {
        let file =
            parse(b"# a comment\n\n  dark.paper  =  #abcdef  \r\nlight.ink = #0A0b0C\n").unwrap();
        assert_eq!(file.values["dark.paper"], (0xAB, 0xCD, 0xEF));
        assert_eq!(file.values["light.ink"], (0x0A, 0x0B, 0x0C));
    }

    #[test]
    fn test_uix_25_a_colour_map_override_is_read_from_the_file_not_the_built_in_table() {
        let file = parse(b"map.viridis.1 = #010203\n").unwrap();
        assert_eq!(file.stops(ColourMap::Viridis)[0], (1, 2, 3));
        assert_eq!(
            file.stops(ColourMap::Viridis)[1],
            ColourMap::Viridis.stops()[1]
        );
        assert_eq!(file.stops(ColourMap::Heat), ColourMap::Heat.stops());
    }
}
