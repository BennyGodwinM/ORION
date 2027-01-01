//! UIX-41: every text ORION shows a user is in the language files, not in the code.
//!
//! - English is in `crates/ui-text/lang/en/*.toml`, one file per source module, and is compiled
//!   into the program. `tr!("pipe_flow.heading")` reads it; an unknown key does not compile.
//! - A text with values names them: `written = "Wrote {files} files to {folder}."`, read as
//!   `tr!("x.written", files = n, folder = name)`. The names must match the English text
//!   exactly, which is also checked when the code is compiled. `{{` and `}}` write a brace.
//! - A constant is declared with `text!`: `pub const HEADING: Text = text!("pipe_flow.heading");`.
//! - Another language is a folder of files with the same names and keys, named after the
//!   language, in `lang/` beside the program (or in `ORION_LANG_DIR`). `ORION_LANG=<name>`
//!   picks it. A key it does not have, or whose `{names}` differ, is shown in English.
//! - `ORION_LANG=longer` is the built-in test language: the English text with every word
//!   stretched, 40 percent longer overall, to find labels that get cut off (UIX-41.2).
//!
//! What stays in the code is listed in `docs/ui-text.md`: dictionary templates and everything
//! another program reads, OpenFOAM and file names, and the diagnostics log.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/english.rs"));

/// The environment variable naming the language to show.
pub const LANGUAGE_VARIABLE: &str = "ORION_LANG";
/// The environment variable naming the folder that holds the language folders.
pub const LANGUAGE_DIR_VARIABLE: &str = "ORION_LANG_DIR";
/// The name of the built-in test language.
pub const LONGER: &str = "longer";

/// A language: one text per entry of [`ENGLISH`], in the same order.
pub type Table = &'static [&'static str];

static ACTIVE: OnceLock<Table> = OnceLock::new();

thread_local! {
    static OVERRIDE: Cell<Option<Table>> = const { Cell::new(None) };
}

/// Byte-wise comparison usable while compiling: -1, 0 or 1.
const fn compare(a: &str, b: &str) -> i8 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] < b[i] {
            return -1;
        }
        if a[i] > b[i] {
            return 1;
        }
        i += 1;
    }
    if a.len() < b.len() {
        -1
    } else if a.len() > b.len() {
        1
    } else {
        0
    }
}

/// The position of `key` in [`ENGLISH`]. Called while compiling, so a missing key is a
/// compile error.
pub const fn id(key: &str) -> usize {
    let (mut low, mut high) = (0, ENGLISH.len());
    while low < high {
        let middle = (low + high) / 2;
        match compare(ENGLISH[middle].0, key) {
            -1 => low = middle + 1,
            1 => high = middle,
            _ => return middle,
        }
    }
    panic!("no such text key in crates/ui-text/lang/en");
}

/// Whether the `{names}` of `template` and `names` are the same set.
const fn same_names(template: &str, names: &[&str]) -> bool {
    let t = template.as_bytes();
    let mut seen = [false; 64];
    if names.len() > seen.len() {
        return false;
    }
    let mut i = 0;
    while i < t.len() {
        if t[i] == b'{' {
            if i + 1 < t.len() && t[i + 1] == b'{' {
                i += 2;
                continue;
            }
            let start = i + 1;
            let mut end = start;
            while end < t.len() && t[end] != b'}' {
                end += 1;
            }
            if end == t.len() {
                return false;
            }
            let mut n = 0;
            let mut found = false;
            while n < names.len() {
                let name = names[n].as_bytes();
                if name.len() == end - start {
                    let mut k = 0;
                    while k < name.len() && name[k] == t[start + k] {
                        k += 1;
                    }
                    if k == name.len() {
                        seen[n] = true;
                        found = true;
                    }
                }
                n += 1;
            }
            if !found {
                return false;
            }
            i = end;
        }
        i += 1;
    }
    let mut n = 0;
    while n < names.len() {
        if !seen[n] {
            return false;
        }
        n += 1;
    }
    true
}

/// Panics (while compiling) unless the English text of `id` takes exactly `names`.
pub const fn check_names(id: usize, names: &[&str]) {
    assert!(
        same_names(ENGLISH[id].1, names),
        "the names given do not match the {{names}} of the English text"
    );
}

fn english() -> Table {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    TABLE.get_or_init(|| ENGLISH.iter().map(|(_, text)| *text).collect())
}

fn table() -> Table {
    OVERRIDE
        .with(Cell::get)
        .unwrap_or_else(|| ACTIVE.get().copied().unwrap_or_else(english))
}

/// The text of entry `id` in the language in use, as written (no values filled in).
pub fn get(id: usize) -> &'static str {
    table()[id]
}

/// The English of a text on screen, for the few places that decide something by a label's
/// words (the icon of a menu item): `shown` itself when no text of the language in use reads so.
pub fn english_of(shown: &str) -> &str {
    let active = table();
    if std::ptr::eq(active, english()) {
        return shown;
    }
    active
        .iter()
        .position(|text| *text == shown)
        .map_or(shown, |id| ENGLISH[id].1)
}

/// A name the code also keeps as a key (a dock panel, an options section) as the window shows
/// it: the `names.*` entry whose English is `name`, or `name` itself when there is none.
pub fn name_shown(name: &str) -> &str {
    if std::ptr::eq(table(), english()) {
        return name;
    }
    let first = ENGLISH.partition_point(|(key, _)| *key < "names.");
    ENGLISH[first..]
        .iter()
        .take_while(|(key, _)| key.starts_with("names."))
        .position(|(_, english)| *english == name)
        .map_or(name, |at| get(first + at))
}

/// The text of entry `id` with its `{names}` replaced by `values`.
pub fn fill(id: usize, values: &[(&str, &dyn fmt::Display)]) -> String {
    use fmt::Write;
    let mut rest = get(id);
    let mut out = String::with_capacity(rest.len());
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..at + 1];
        let after = &rest[at + 1..];
        if let Some(after) = after.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
            continue;
        }
        let value = (brace == "{")
            .then(|| after.split_once('}'))
            .flatten()
            .and_then(|(name, tail)| {
                let value = values.iter().find(|(n, _)| *n == name)?.1;
                Some((value, tail))
            });
        match value {
            Some((value, tail)) => {
                // Writing to a String cannot fail.
                let _ = write!(out, "{value}");
                rest = tail;
            }
            None => {
                out.push_str(brace);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text for a key, in the language in use: `tr!("a.b")` is a `&'static str`,
/// `tr!("a.c", count = n)` is a `String` with `{count}` filled in.
#[macro_export]
macro_rules! tr {
    ($key:literal) => {{
        const ID: usize = $crate::id($key);
        $crate::get(ID)
    }};
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        const ID: usize = $crate::id($key);
        const _: () = $crate::check_names(ID, &[$(stringify!($name)),+]);
        $crate::fill(ID, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),+])
    }};
}

/// A [`Text`] constant for a key.
#[macro_export]
macro_rules! text {
    ($key:literal) => {{
        const ID: usize = $crate::id($key);
        $crate::Text::new(ID)
    }};
}

/// A named text, for `const` and `static` items: it is read in the language in use each time it
/// is shown. It dereferences to `str`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Text(usize);

impl Text {
    pub const fn new(id: usize) -> Self {
        Self(id)
    }

    pub fn get(self) -> &'static str {
        get(self.0)
    }
}

impl std::ops::Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.get()
    }
}

impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        self.get()
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.get(), f)
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.get(), f)
    }
}

impl From<Text> for &'static str {
    fn from(text: Text) -> Self {
        text.get()
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.get().to_string()
    }
}

impl From<Text> for std::borrow::Cow<'static, str> {
    fn from(text: Text) -> Self {
        text.get().into()
    }
}

#[cfg(feature = "egui")]
impl From<Text> for egui::WidgetText {
    fn from(text: Text) -> Self {
        text.get().into()
    }
}

#[cfg(feature = "egui")]
impl From<Text> for egui::RichText {
    fn from(text: Text) -> Self {
        text.get().into()
    }
}

macro_rules! compare_with {
    ($($other:ty),+) => {$(
        impl PartialEq<$other> for Text {
            fn eq(&self, other: &$other) -> bool {
                self.get() == &other[..]
            }
        }
        impl PartialEq<Text> for $other {
            fn eq(&self, other: &Text) -> bool {
                &self[..] == other.get()
            }
        }
    )+};
}
compare_with!(str, String);

impl<'a> PartialEq<&'a str> for Text {
    fn eq(&self, other: &&'a str) -> bool {
        self.get() == *other
    }
}

impl PartialEq<Text> for &str {
    fn eq(&self, other: &Text) -> bool {
        *self == other.get()
    }
}

impl PartialEq<Text> for &String {
    fn eq(&self, other: &Text) -> bool {
        self.as_str() == other.get()
    }
}

/// The key of every entry, with its text in `language`.
pub fn entries(language: Table) -> impl Iterator<Item = (&'static str, &'static str)> {
    ENGLISH
        .iter()
        .map(|(key, _)| *key)
        .zip(language.iter().copied())
}

/// The built-in test language: every word stretched so each text is at least 40 percent longer.
pub fn longer_language() -> Table {
    static TABLE: OnceLock<Vec<&'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        ENGLISH
            .iter()
            .map(|(_, text)| &*Box::leak(stretch(text).into_boxed_str()))
            .collect()
    })
}

/// `text` with its words lengthened by repeating letters (vowels first), by at least 40 percent
/// of the text's length. `{names}` are left alone. Text with no letters is unchanged.
pub fn stretch(text: &str) -> String {
    let mut inside = 0usize;
    let mut plain = 0usize;
    let open: Vec<(char, bool)> = text
        .chars()
        .map(|c| {
            let keep = match c {
                '{' => {
                    inside += 1;
                    true
                }
                '}' => {
                    inside = inside.saturating_sub(1);
                    true
                }
                _ => inside > 0,
            };
            if !keep {
                plain += 1;
            }
            (c, keep)
        })
        .collect();
    let letters = open
        .iter()
        .filter(|(c, keep)| !keep && c.is_alphabetic())
        .count();
    if letters == 0 {
        return text.to_string();
    }
    let extra = (plain * 2).div_ceil(5);
    let mut out = String::with_capacity(text.len() + extra);
    let (mut done, mut added) = (0usize, 0usize);
    for (c, keep) in open {
        out.push(c);
        if keep || !c.is_alphabetic() {
            continue;
        }
        done += 1;
        // Spread the extra letters evenly over the letters.
        let due = (extra * done).div_ceil(letters);
        while added < due {
            out.extend(c.to_lowercase());
            added += 1;
        }
    }
    out
}

/// Reads the language folder `dir`: the same file names and keys as `lang/en`. Returns the
/// table and one line for each problem (the text concerned stays English).
pub fn read_language(dir: &Path) -> Result<(Table, Vec<String>), std::io::Error> {
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let Some(namespace) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| text.parse::<toml::Table>().map_err(|e| e.to_string()));
        match parsed {
            Ok(table) => {
                for (name, value) in table {
                    if let Some(value) = value.as_str() {
                        found.insert(format!("{namespace}.{name}"), value.to_string());
                    }
                }
            }
            Err(e) => problems.push(format!("{namespace}.toml: {e}")),
        }
    }
    let table: Vec<&'static str> = ENGLISH
        .iter()
        .map(|(key, english)| match found.remove(*key) {
            Some(text) if same_placeholders(english, &text) => &*Box::leak(text.into_boxed_str()),
            Some(_) => {
                problems.push(format!("{key}: its {{names}} differ from the English text"));
                english
            }
            None => english,
        })
        .collect();
    problems.extend(found.keys().map(|key| format!("{key}: no such text")));
    Ok((table.leak(), problems))
}

/// The `{names}` of a text, sorted.
pub fn placeholders(text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        let after = &rest[at + 1..];
        if let Some(after) = after.strip_prefix('{') {
            rest = after;
            continue;
        }
        let Some((name, tail)) = after.split_once('}') else {
            break;
        };
        names.push(name);
        rest = tail;
    }
    names.sort_unstable();
    names.dedup();
    names
}

fn same_placeholders(english: &str, other: &str) -> bool {
    placeholders(english) == placeholders(other)
}

/// The folder holding the language folders: `ORION_LANG_DIR`, else `lang` beside the program.
pub fn language_root() -> Option<PathBuf> {
    match std::env::var_os(LANGUAGE_DIR_VARIABLE) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => Some(std::env::current_exe().ok()?.parent()?.join("lang")),
    }
}

/// Picks the language named by `ORION_LANG`, once, before any text is shown. Returns the lines
/// to report (none when the variable is unset or names English).
pub fn start_from_environment() -> Vec<String> {
    let Ok(name) = std::env::var(LANGUAGE_VARIABLE) else {
        return Vec::new();
    };
    match name.as_str() {
        "" | "en" => Vec::new(),
        LONGER => {
            let _ = ACTIVE.set(longer_language());
            Vec::new()
        }
        _ => {
            let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            let read = language_root()
                .filter(|_| plain)
                .map(|root| read_language(&root.join(&name)));
            match read {
                Some(Ok((table, problems))) => {
                    let _ = ACTIVE.set(table);
                    problems
                }
                _ => vec![format!(
                    "{LANGUAGE_VARIABLE}={name}: no such language folder; showing English"
                )],
            }
        }
    }
}

/// Runs `body` with `language` on this thread only (for tests and audits).
pub fn with_language<T>(language: Table, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<Table>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|o| o.set(self.0));
        }
    }
    let _restore = Restore(OVERRIDE.with(|o| o.replace(Some(language))));
    body()
}

#[cfg(test)]
mod tests;
