//! UIX-30: the 3D view and the plots follow the theme in use. Every screen of the hover audit is
//! drawn with a theme file that changes the surface colours; no screen may still paint one of the
//! built-in ones.

use crate::theme::{color32, Mode, DARK};
use crate::theme_file::ThemeFile;

/// The surfaces a theme paints, with a marker colour for each that no built-in theme uses.
const SURFACES: [(&str, (u8, u8, u8)); 4] = [
    ("dark.paper", (0x08, 0x20, 0x08)),
    ("dark.fill", (0x10, 0x30, 0x10)),
    ("dark.control", (0x20, 0x48, 0x20)),
    ("dark.viewport.background", (0x18, 0x3C, 0x18)),
];

/// The fills of the filled rectangles of `shape`, fully opaque ones only (a shadow or a dimmed
/// backdrop is see-through black).
fn fills(shape: &egui::Shape, out: &mut Vec<(egui::Color32, egui::Rect)>) {
    match shape {
        egui::Shape::Rect(r) if r.fill.a() == 255 => out.push((r.fill, r.rect)),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| fills(s, out)),
        _ => {}
    }
}

#[test]
fn test_uix_30_every_screen_follows_the_theme_in_use() {
    let file = ThemeFile {
        values: SURFACES
            .iter()
            .map(|(name, colour)| (name.to_string(), *colour))
            .collect(),
    };
    // A misspelt token name would leave that surface unchanged and the test blind to it.
    for (name, _) in SURFACES {
        assert!(
            crate::theme_file::token_names().iter().any(|n| n == name),
            "no token {name}"
        );
    }
    crate::theme_file::activate(Some(file));
    let built_in = [DARK.paper, DARK.fill, DARK.control, DARK.viewport_bg].map(color32);
    let mut screens = 0;
    let mut stale = Vec::new();
    let mut seen_markers = std::collections::HashSet::new();
    super::tooltip_audit::walk_screens(&mut |name, _dialog, ctx, app, clock| {
        ctx.set_visuals(crate::theme_file::visuals(Mode::Dark));
        let mut drawn = Vec::new();
        for _ in 0..3 {
            *clock += 0.1;
            let out = super::tooltip_audit::frame_at(ctx, app, vec![], *clock);
            drawn.clear();
            out.shapes.iter().for_each(|s| fills(&s.shape, &mut drawn));
        }
        screens += 1;
        for (fill, rect) in drawn {
            if built_in.contains(&fill) && rect.is_positive() {
                stale.push(format!("{name}: {fill:?} at {rect:?}"));
            }
            if let Some((token, _)) = SURFACES.iter().find(|(_, c)| color32(*c) == fill) {
                seen_markers.insert(*token);
            }
        }
    });
    crate::theme_file::activate(None);
    stale.sort();
    stale.dedup();
    assert!(screens >= 20, "only {screens} screens were scanned");
    assert_eq!(seen_markers.len(), SURFACES.len(), "{seen_markers:?}");
    assert!(
        stale.is_empty(),
        "{} elements keep the old theme: {stale:#?}",
        stale.len()
    );
}
