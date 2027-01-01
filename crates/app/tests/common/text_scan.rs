//! UIX-41.1: finds the string literals a user could read in shipped code. What counts is
//! written in `docs/ui-text.md`; the rules here follow it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A comment with this marker, on the literal's line or in the comment block above it, says the
/// literal is not text for a user (and why).
pub const MARKER: &str = "not-ui-text";
/// A comment with this marker exempts the whole item or statement that follows it (a table of
/// names, a function that writes a file).
pub const BLOCK_MARKER: &str = "not-ui-text-block";
/// A `//!` line with this marker exempts the whole file (a writer of another program's input).
pub const FILE_MARKER: &str = "not-ui-text-file";

/// The crates whose text is not the application's: developer tools, the stand-in for the
/// solver, the generators of the help wiki and example pack, and the language files' loader.
pub const NOT_APPLICATION: [&str; 6] = [
    "spec-check",
    "readme-status",
    "stub-backend",
    "example-pack",
    "wiki",
    "ui-text",
];

/// Macros whose text only a developer reads (the diagnostics log, panics), or that match text.
const DEVELOPER_MACROS: [&str; 20] = [
    "trace",
    "debug",
    "info",
    "warn",
    "error",
    "log",
    "panic",
    "unreachable",
    "todo",
    "unimplemented",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "matches",
    "env",
    "option_env",
    "include_str",
    "include_bytes",
];

/// Calls whose text argument is matched against data, or handed to another program.
const DATA_CALLS: [&str; 22] = [
    "starts_with",
    "ends_with",
    "contains",
    "strip_prefix",
    "strip_suffix",
    "split",
    "split_once",
    "rsplit",
    "rsplit_once",
    "find",
    "rfind",
    "replace",
    "trim_start_matches",
    "trim_end_matches",
    "eq_ignore_ascii_case",
    "arg",
    "args",
    "env",
    "env_remove",
    "join",
    "get",
    "expect",
];

/// Calls that show their text: any word in them is on screen.
const SCREEN_CALLS: [&str; 16] = [
    "label",
    "button",
    "heading",
    "small_button",
    "on_hover_text",
    "on_disabled_hover_text",
    "hint_text",
    "selectable_label",
    "selectable_value",
    "checkbox",
    "radio",
    "radio_value",
    "strong",
    "weak",
    "colored_label",
    "monospace",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Str,
    Ident,
    Punct,
    Comment,
    Other,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    /// The source text; for a string literal its value.
    pub text: String,
    /// Byte offsets in the source.
    pub start: usize,
    pub end: usize,
    pub line: usize,
}

/// The value of a string literal's body (escapes resolved; `\` line breaks joined).
fn unescape(body: &str) -> String {
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\n') => {
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
            }
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('x') => {
                let code: String = chars.by_ref().take(2).collect();
                out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            Some('u') => {
                let code: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The tokens of a source file.
pub fn tokens(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let n = bytes.len();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
    while i < n {
        let c = bytes[i];
        let start = i;
        let start_line = line;
        let kind;
        let mut text = None;
        if c.is_ascii_whitespace() {
            line += usize::from(c == b'\n');
            i += 1;
            continue;
        }
        if source[i..].starts_with("//") {
            i += source[i..].find('\n').unwrap_or(n - i);
            kind = Kind::Comment;
        } else if source[i..].starts_with("/*") {
            let mut depth = 1;
            i += 2;
            while i < n && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            kind = Kind::Comment;
        } else if let Some((hashes, body)) = raw_string_start(source, i) {
            let close = format!("\"{}", "#".repeat(hashes));
            let len = source[body..].find(&close).unwrap_or(n - body);
            text = Some(source[body..body + len].to_string());
            i = (body + len + close.len()).min(n);
            kind = Kind::Str;
        } else if c == b'"' || ((c == b'b' || c == b'c') && bytes.get(i + 1) == Some(&b'"')) {
            let byte = c == b'b';
            let body = i + if c == b'"' { 1 } else { 2 };
            i = body;
            while i < n && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            text = Some(unescape(&source[body..i.min(n)]));
            i += 1;
            kind = if byte { Kind::Other } else { Kind::Str };
        } else if c == b'\'' {
            // A char literal or a lifetime.
            let mut chars = source[i + 1..].chars();
            let first = chars.next().unwrap_or(' ');
            if first == '\\' {
                i += 3;
                while i < n && bytes[i] != b'\'' {
                    i += 1;
                }
                i += 1;
            } else if chars.next() == Some('\'') {
                i += 2 + first.len_utf8();
            } else {
                i += 1;
                while i < n && word(bytes[i]) {
                    i += 1;
                }
            }
            kind = Kind::Other;
        } else if word(c) {
            while i < n && word(bytes[i]) {
                i += 1;
            }
            kind = if c.is_ascii_digit() {
                Kind::Other
            } else {
                Kind::Ident
            };
        } else {
            let two = ["::", "=>", "->", "==", "!=", "||", "&&", ".."];
            i += if two.iter().any(|t| bytes[i..].starts_with(t.as_bytes())) {
                2
            } else {
                1
            };
            kind = Kind::Punct;
        }
        let i_end = i.min(n);
        line += source[start..i_end].matches('\n').count();
        out.push(Token {
            kind,
            text: text.unwrap_or_else(|| source[start..i_end].to_string()),
            start,
            end: i_end,
            line: start_line,
        });
        i = i_end;
    }
    out
}

/// For a raw string at `i`: the number of `#` and where its body starts.
fn raw_string_start(source: &str, i: usize) -> Option<(usize, usize)> {
    let bytes = source.as_bytes();
    if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
        return None;
    }
    let rest = source[i..].strip_prefix('r').or_else(|| {
        source[i..]
            .strip_prefix("br")
            .or_else(|| source[i..].strip_prefix("cr"))
    })?;
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    rest[hashes..]
        .starts_with('"')
        .then(|| (hashes, source.len() - rest.len() + hashes + 1))
}

fn is(token: Option<&Token>, text: &str) -> bool {
    token.is_some_and(|t| t.kind != Kind::Str && t.text == text)
}

/// The index just past the `]`, `)` or `}` matching the opener at `open`.
fn past_matching(code: &[Token], open: usize) -> usize {
    let mut depth = 0usize;
    for (k, t) in code.iter().enumerate().skip(open) {
        if t.kind != Kind::Punct {
            continue;
        }
        match t.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
    }
    code.len()
}

/// The shipped code of a file: its tokens without test items and attributes. Also returns the
/// modules declared test-only (`#[cfg(test)] mod x;`).
fn shipped_tokens(all: &[Token]) -> (Vec<Token>, Vec<String>) {
    let code: Vec<Token> = all
        .iter()
        .filter(|t| t.kind != Kind::Comment)
        .cloned()
        .collect();
    let mut out = Vec::new();
    let mut test_modules = Vec::new();
    let mut i = 0;
    while i < code.len() {
        let bracket = if is(code.get(i), "#") && is(code.get(i + 1), "!") {
            i + 2
        } else {
            i + 1
        };
        if !(is(code.get(i), "#") && is(code.get(bracket), "[")) {
            out.push(code[i].clone());
            i += 1;
            continue;
        }
        let end = past_matching(&code, bracket);
        let attribute: String = code[bracket..end].iter().map(|t| t.text.as_str()).collect();
        i = end;
        if !(attribute == "[test]"
            || attribute.starts_with("[cfg(test")
            || attribute.starts_with("[cfg(all(test"))
        {
            continue;
        }
        // Skip the item: further attributes, then to its end.
        while is(code.get(i), "#") {
            i = past_matching(&code, i + 1);
        }
        let mut depth = 0i32;
        let first = i;
        while i < code.len() {
            let t = &code[i];
            i += 1;
            if t.kind != Kind::Punct {
                continue;
            }
            match t.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth < 0 {
                        i -= 1;
                        break;
                    }
                    if depth == 0 && t.text == "}" {
                        break;
                    }
                }
                ";" | "," if depth == 0 => {
                    let item = &code[first..i];
                    if let [.., m, name, semicolon] = item {
                        if m.text == "mod" && semicolon.text == ";" {
                            test_modules.push(name.text.clone());
                        }
                    }
                    break;
                }
                _ => {}
            }
        }
    }
    (out, test_modules)
}

/// An open bracket around a literal.
struct Frame {
    open: char,
    /// The function, method or macro called, or the path before a brace.
    callee: String,
    is_macro: bool,
    /// Its index in the token list.
    at: usize,
}

/// The words of `value` outside `{…}`: whether there is one, and the text without them.
fn words(value: &str) -> (bool, String) {
    let mut plain = String::new();
    let mut rest = value;
    while let Some(at) = rest.find('{') {
        plain.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        if let Some(after) = after.strip_prefix('{') {
            plain.push('{');
            rest = after;
            continue;
        }
        match after.split_once('}') {
            Some((name, tail)) if !name.contains(['"', '\n', ' ']) => rest = tail,
            _ => {
                plain.push('{');
                rest = after;
            }
        }
    }
    plain.push_str(rest);
    let has_word = plain
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.chars().count() >= 2);
    (has_word, plain)
}

/// Text that is a line of another program's input (an OpenFOAM or SU2 file, markup, JSON,
/// a shell line), not prose.
fn is_machine_text(value: &str) -> bool {
    const PARTS: [&str; 16] = [
        "FoamFile", ";\n", "{\n", "\n}", "; }", ";}", "{ type ", "{{ type ", "</", "/>", "<< /",
        "{\"", "{{\"", "2>&1", "\":", "$WM_",
    ];
    const STARTS: [&str; 7] = ["#!", "#include", "<", "//", "/*", "%%", "$"];
    let trimmed = value.trim();
    // `NMARK= {}`: an SU2 or ini line.
    let assignment = trimmed.split_once('=').is_some_and(|(key, _)| {
        key.len() > 2
            && key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    });
    assignment
        || trimmed.ends_with(';')
        || PARTS.iter().any(|p| value.contains(p))
        || STARTS.iter().any(|p| trimmed.starts_with(p))
}

/// Whether `value` reads as text a person would see: words with a space, or one capitalised
/// word. In a call that puts it on screen, any word counts.
pub fn is_text(value: &str, on_screen: bool) -> bool {
    let (has_word, plain) = words(value);
    if !has_word || is_machine_text(value) {
        return false;
    }
    let bare = plain.trim_matches(|c: char| !c.is_alphabetic());
    let mut letters = bare.chars();
    let capitalised = letters.next().is_some_and(char::is_uppercase)
        && bare.chars().count() >= 2
        && letters.all(char::is_lowercase);
    on_screen || plain.contains(char::is_whitespace) || capitalised || bare == "OK"
}

/// One literal a user could read.
#[derive(Clone, Debug)]
pub struct Found {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub value: String,
}

/// The line on which the item or statement starting at `code[from]` ends: at a `;` or `,` of
/// its own level, at the brace that closes its body, or where its surroundings close.
fn item_end_line(code: &[&Token], from: usize) -> usize {
    let mut depth = 0i32;
    let mut last = code[from].line;
    for t in &code[from..] {
        if t.kind == Kind::Punct {
            match t.text.as_str() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => {
                    depth -= 1;
                    if depth < 0 {
                        return last;
                    }
                    if depth == 0 && t.text == "}" {
                        return t.line;
                    }
                }
                ";" | "," if depth == 0 => return t.line,
                _ => {}
            }
        }
        last = t.line;
    }
    last
}

/// Lines exempted by a marker: the marked line and the code line after a marker comment, or
/// the whole item after a block marker.
fn marked_lines(all: &[Token]) -> BTreeSet<usize> {
    let mut lines = BTreeSet::new();
    let code: Vec<&Token> = all.iter().filter(|t| t.kind != Kind::Comment).collect();
    for comment in all.iter().filter(|t| t.kind == Kind::Comment) {
        if !comment.text.contains(MARKER) {
            continue;
        }
        lines.insert(comment.line);
        // A marker after code on its line speaks for that line only.
        let from = code.partition_point(|t| t.start < comment.start);
        let trails = from > 0 && code[from - 1].line == comment.line;
        if from == code.len() || trails {
            continue;
        }
        if comment.text.contains(BLOCK_MARKER) {
            lines.extend(code[from].line..=item_end_line(&code, from));
        } else {
            lines.insert(code[from].line);
        }
    }
    lines
}

/// The doc comments clap shows as `--help` text: those inside an item that derives one of its
/// traits. One per block of `///` lines.
fn clap_help(all: &[Token]) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        if !(is(all.get(i), "#") && is(all.get(i + 1), "[") && is(all.get(i + 2), "derive")) {
            i += 1;
            continue;
        }
        let end = past_matching(all, i + 1);
        let derives = all[i..end].iter().any(|t| {
            matches!(
                t.text.as_str(),
                "Parser" | "Subcommand" | "Args" | "ValueEnum"
            )
        });
        i = end;
        if !derives {
            continue;
        }
        // The item's own doc comment comes before or after the derive; its fields' inside it.
        let Some(open) = (i..all.len()).find(|k| is(all.get(*k), "{")) else {
            break;
        };
        let close = past_matching(all, open);
        let mut previous_line = 0;
        for t in &all[i..close] {
            if t.kind != Kind::Comment || !t.text.starts_with("///") {
                continue;
            }
            if t.line != previous_line + 1 {
                found.push(Found {
                    line: t.line,
                    start: t.start,
                    end: t.end,
                    value: t.text[3..].trim().to_string(),
                });
            } else if let Some(last) = found.last_mut() {
                last.value.push(' ');
                last.value.push_str(t.text[3..].trim());
                last.end = t.end;
            }
            previous_line = t.line;
        }
        i = close;
    }
    found
}

/// Every literal of `source` a user could read, and the modules it declares test-only.
pub fn scan(source: &str) -> (Vec<Found>, Vec<String>) {
    let all = tokens(source);
    if all.iter().any(|t| {
        t.kind == Kind::Comment && t.text.starts_with("//!") && t.text.contains(FILE_MARKER)
    }) {
        return (Vec::new(), shipped_tokens(&all).1);
    }
    let marked = marked_lines(&all);
    let (code, test_modules) = shipped_tokens(&all);
    let mut found = Vec::new();
    let mut frames: Vec<Frame> = Vec::new();
    for (i, t) in code.iter().enumerate() {
        if t.kind == Kind::Punct {
            match t.text.as_str() {
                "(" | "[" | "{" => {
                    let before = |back: usize| i.checked_sub(back).and_then(|k| code.get(k));
                    let (callee, is_macro) = match before(1) {
                        Some(p) if p.text == "!" => (before(2).map(|t| t.text.clone()), true),
                        Some(p) if p.kind == Kind::Ident => (Some(p.text.clone()), false),
                        _ => (None, false),
                    };
                    frames.push(Frame {
                        open: t.text.chars().next().unwrap_or('('),
                        callee: callee.unwrap_or_default(),
                        is_macro,
                        at: i,
                    });
                }
                ")" | "]" | "}" => {
                    frames.pop();
                }
                _ => {}
            }
            continue;
        }
        if t.kind != Kind::Str || marked.contains(&t.line) {
            continue;
        }
        if frames
            .iter()
            .any(|f| f.is_macro && DEVELOPER_MACROS.contains(&f.callee.as_str()))
        {
            continue;
        }
        // The innermost call (looking out through arrays and `vec![..]`).
        let call = frames
            .iter()
            .rev()
            .find(|f| !(f.open == '[' || f.callee == "vec" && f.is_macro));
        if call.is_some_and(|f| !f.is_macro && DATA_CALLS.contains(&f.callee.as_str())) {
            continue;
        }
        let previous = i.checked_sub(1).and_then(|k| code.get(k));
        let next = code.get(i + 1);
        if is(previous, "==") || is(previous, "!=") || is(next, "==") || is(next, "!=") {
            continue;
        }
        // A match pattern: `"x" =>`, `"x" | "y" =>`, `Some("x") =>`, `("x", 2) =>`.
        let mut after = i + 1;
        if let Some(frame) = frames.last() {
            let pattern_like = frame.open != '{'
                && !frame.is_macro
                && matches!(frame.callee.as_str(), "" | "Some" | "Ok" | "Err" | "match");
            if pattern_like {
                after = past_matching(&code, frame.at);
            }
        }
        if is(next, "=>") || is(next, "|") || is(code.get(after), "=>") {
            continue;
        }
        let on_screen = call.is_some_and(|f| SCREEN_CALLS.contains(&f.callee.as_str()));
        if is_text(&t.text, on_screen) {
            found.push(Found {
                line: t.line,
                start: t.start,
                end: t.end,
                value: t.text.clone(),
            });
        }
    }
    found.extend(
        clap_help(&all)
            .into_iter()
            .filter(|f| !marked.contains(&f.line)),
    );
    found.sort_by_key(|f| f.start);
    (found, test_modules)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if !path.ends_with("tests") {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_name()
                .is_some_and(|n| n == "tests.rs" || n.to_string_lossy().ends_with("_tests.rs"))
        {
            out.push(path);
        }
    }
}

/// `crates/` of this repository.
pub fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// For each shipped source file of the application (path under `crates/`, with `/`), the
/// literals a user could read in it.
pub fn scan_application() -> Vec<(String, Vec<Found>)> {
    let root = crates_dir();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let entry = entry.unwrap();
        let src = entry.path().join("src");
        let name = entry.file_name().to_string_lossy().into_owned();
        if src.is_dir() && !NOT_APPLICATION.contains(&name.as_str()) {
            rust_files(&src, &mut files);
        }
    }
    files.sort();
    let mut scanned = Vec::new();
    let mut test_paths = Vec::new();
    for path in files {
        let source = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        let (found, test_modules) = scan(&source);
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let parent = path.parent().unwrap();
        let base = if matches!(stem.as_str(), "mod" | "lib" | "main") {
            parent.to_path_buf()
        } else {
            parent.join(&stem)
        };
        for module in test_modules {
            test_paths.push(base.join(format!("{module}.rs")));
            test_paths.push(base.join(module));
        }
        scanned.push((path, found));
    }
    scanned
        .into_iter()
        .filter(|(path, _)| !test_paths.iter().any(|t| path.starts_with(t)))
        .map(|(path, found)| {
            let relative = path.strip_prefix(&root).unwrap();
            (relative.to_string_lossy().replace('\\', "/"), found)
        })
        .collect()
}
