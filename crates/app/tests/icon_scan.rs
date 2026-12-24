//! UIX-31.1 / UIX-31.3: one icon set, drawn as vectors by `widgets/tool_button.rs`. A scan of
//! the shipped sources of every crate finds no character used as an icon (emoji, symbol,
//! geometric shape or icon-font glyph), no other way of putting a picture on a control, no
//! raster picture besides ORION's own application mark, and no icon colour outside the theme.

mod common;

use common::source_scan::{shipped_files, shipped_source, string_literals};

/// Whether a text character works as an icon: technical, geometric and dingbat symbols, emoji,
/// and the private-use area icon fonts live in.
fn is_icon_glyph(c: char) -> bool {
    matches!(u32::from(c),
        0x2300..=0x23FF
        | 0x2460..=0x27BF
        | 0x2900..=0x2BFF
        | 0xE000..=0xF8FF
        | 0xFE0F
        | 0x1F000..=0x1FAFF)
}

/// The characters written as `\u{..}` escapes in `literal_source`.
fn escaped_chars(source: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    source.lines().enumerate().flat_map(|(n, line)| {
        let code = line.split("//").next().unwrap_or("");
        code.split("\\u{").skip(1).filter_map(move |rest| {
            let hex = rest.split('}').next()?;
            Some((n + 1, char::from_u32(u32::from_str_radix(hex, 16).ok()?)?))
        })
    })
}

/// Arrows are words in ORION's prose ("1 → 3"); alone on a control they would be icons.
fn is_lone_symbol(text: &str) -> bool {
    let mut chars = text.trim().chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphanumeric())
}

#[test]
fn test_uix_31_no_text_character_is_used_as_an_icon() {
    let mut found = Vec::new();
    let mut files = 0;
    for path in shipped_files() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // Not text: WSL's stand-ins for characters a Windows file name cannot hold.
        if path.ends_with("wsl2-bridge/src/installation.rs") {
            continue;
        }
        files += 1;
        let source = shipped_source(&path);
        let literals = string_literals(&source);
        for (line, text) in &literals {
            for c in text.chars().filter(|c| is_icon_glyph(*c)) {
                found.push(format!("{name}:{line}: U+{:04X}", u32::from(c)));
            }
        }
        for (line, c) in escaped_chars(&source).filter(|(_, c)| is_icon_glyph(*c)) {
            found.push(format!("{name}:{line}: U+{:04X}", u32::from(c)));
        }
        // A button whose whole text is one symbol ("×", "▸", "?", "+") is an icon in text.
        for (n, line) in source.lines().enumerate() {
            let button = [".button(", ".small_button(", "Button::new("];
            if button.iter().any(|b| line.contains(b)) {
                for (_, text) in string_literals(line) {
                    if is_lone_symbol(&text) {
                        found.push(format!("{name}:{}: button text '{text}'", n + 1));
                    }
                }
            }
        }
    }
    assert!(files > 100, "only {files} files read");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn test_uix_31_the_scan_finds_a_glyph_icon() {
    assert!(['✕', '⏶', '▶', '⚙', '🔍', '\u{F001}']
        .into_iter()
        .all(is_icon_glyph));
    assert!(!"Cd → 0.5 · m²/s² … — ≤ √2 Ω".chars().any(is_icon_glyph));
    assert!(is_lone_symbol("?") && is_lone_symbol("×") && !is_lone_symbol("x2"));
}

/// The only raster pictures the program embeds: ORION's application mark, as the window and
/// taskbar icon and as the mark at the left of the top bar. They are the product's identity,
/// not icons of the UI's one set.
const APPLICATION_MARK: [&str; 2] = ["orion-256.png", "orion-64.png"];

#[test]
fn test_uix_31_no_icon_is_a_raster_picture() {
    let mut found = Vec::new();
    let mut marks = 0;
    for path in shipped_files() {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let source = shipped_source(&path);
        for (line, text) in string_literals(&source) {
            let lower = text.to_ascii_lowercase();
            let embedded = lower.contains('/')
                && [".png", ".jpg", ".jpeg", ".ico", ".bmp", ".gif", ".svg"]
                    .iter()
                    .any(|e| lower.ends_with(e));
            if embedded {
                if APPLICATION_MARK.iter().any(|m| text.ends_with(m)) {
                    marks += 1;
                } else {
                    found.push(format!("{name}:{line}: {text}"));
                }
            }
        }
        for picture in [
            "egui::Image",
            "ImageButton",
            "include_image!",
            "egui_extras",
        ] {
            if source.contains(picture) {
                found.push(format!("{name}: {picture}"));
            }
        }
    }
    assert_eq!(marks, APPLICATION_MARK.len(), "the application mark moved");
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn test_uix_31_icon_colours_come_from_the_theme() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/widgets/tool_button.rs");
    let source = shipped_source(&path);
    for colour in ["Color32::", "from_rgb", "from_gray", "Rgba"] {
        for line in source.lines().filter(|l| l.contains(colour)) {
            // The placeholder egui replaces with the button's own (theme) text colour.
            assert!(
                line.contains("Color32::PLACEHOLDER")
                    || line.contains("color: egui::Color32")
                    || line.contains("Option<egui::Color32>"),
                "a colour of its own: {line}"
            );
        }
    }
}
