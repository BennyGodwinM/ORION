//! UIX-31: one icon set, one stroke width on one grid, the standard symbol for each common
//! action wherever a button offers it, and theme colours that follow the theme. The walk audit
//! reads every screen state the tooltip audit walks, dialogs and results included.

use std::collections::{BTreeSet, HashSet};

use super::tooltip_audit::{controls, frame_at, walk_everything};
use super::*;
use crate::widgets::tool_button::{
    take_drawn, take_drawn_actions, DrawnIcon, Icon, Part, COMMON_ACTIONS, GRID, ICON_SIZE,
    ICON_STROKE,
};

/// The shapes of `output`, groups opened.
fn shapes(output: &egui::FullOutput) -> Vec<&egui::Shape> {
    fn open<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
        match shape {
            egui::Shape::Vec(list) => list.iter().for_each(|s| open(s, out)),
            s => out.push(s),
        }
    }
    let mut out = Vec::new();
    output.shapes.iter().for_each(|c| open(&c.shape, &mut out));
    out
}

/// The visible (width, colour) of every stroke and dot painted wholly inside `rect`.
fn marks_in(output: &egui::FullOutput, rect: egui::Rect) -> Vec<(Option<f32>, egui::Color32)> {
    let solid = |mode: egui::epaint::ColorMode| match mode {
        egui::epaint::ColorMode::Solid(c) => c,
        egui::epaint::ColorMode::UV(_) => egui::Color32::TRANSPARENT,
    };
    let room = rect.expand(ICON_STROKE);
    let mut marks = Vec::new();
    for shape in shapes(output) {
        let bounds = shape.visual_bounding_rect();
        if !room.contains_rect(bounds) {
            continue;
        }
        match shape {
            egui::Shape::LineSegment { stroke, .. } => {
                marks.push((Some(stroke.width), solid(stroke.color.clone())))
            }
            egui::Shape::Path(p) => {
                marks.push((Some(p.stroke.width), solid(p.stroke.color.clone())))
            }
            egui::Shape::Circle(c) if c.stroke.width > 0.0 => {
                marks.push((Some(c.stroke.width), c.stroke.color))
            }
            egui::Shape::Circle(c) => marks.push((None, c.fill)),
            _ => {}
        }
    }
    marks.retain(|(_, color)| *color != egui::Color32::TRANSPARENT);
    marks
}

/// UIX-31.2: every icon of the set is whole points of the one grid, inside its margin, and is
/// painted with the one stroke width.
#[test]
fn test_uix_31_every_icon_is_on_one_grid_with_one_stroke_width() {
    assert_eq!((GRID, ICON_STROKE), (24, 1.5), "style guide A.4");
    for icon in Icon::ALL {
        let points: Vec<(u8, u8)> = icon
            .parts()
            .iter()
            .flat_map(|part| match *part {
                Part::Line(list) | Part::Closed(list) => list.to_vec(),
                Part::Ring((x, y), r) => vec![(x - r, y - r), (x + r, y + r)],
                Part::Dot(centre) => vec![centre],
            })
            .collect();
        assert!(!points.is_empty(), "{icon:?} draws nothing");
        for (x, y) in points {
            assert!(
                (2..=22).contains(&x) && (2..=22).contains(&y),
                "{icon:?}: ({x}, {y}) is outside the grid's margin"
            );
        }
        let ctx = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                rect = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::splat(ICON_SIZE));
                icon.paint(ui.painter(), rect, egui::Color32::WHITE);
            });
        });
        let marks = marks_in(&output, rect);
        assert!(!marks.is_empty(), "{icon:?} painted nothing");
        for (width, _) in marks {
            assert!(
                width.is_none_or(|w| w == ICON_STROKE),
                "{icon:?}: {width:?}"
            );
        }
    }
    let distinct: HashSet<String> = Icon::ALL
        .iter()
        .map(|i| format!("{:?}", i.parts()))
        .collect();
    assert_eq!(distinct.len(), Icon::ALL.len(), "two icons look the same");
}

/// UIX-31.4: the style guide's table lists the 12 actions and the icon the app gives each.
#[test]
fn test_uix_31_the_style_guide_lists_the_symbol_of_each_common_action() {
    let guide = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/brand.md"),
    )
    .unwrap();
    for (action, icon) in COMMON_ACTIONS {
        let row = format!("| {action} | `{icon:?}` |");
        assert!(guide.contains(&row), "docs/design/brand.md lacks {row}");
    }
}

/// Buttons with an action word that do not offer the action: three go to another page, and
/// "Settings" is the heading of the study results column that sorts by a case's settings.
const NOT_THE_ACTION: [&str; 4] = [
    "Open in wiki",
    "Open Mesh Workspace",
    "Open Mesh",
    "Settings",
];

/// The common action a button's label offers, and the icon it must carry.
fn expected_icon(label: &str) -> Option<Icon> {
    if NOT_THE_ACTION.contains(&label) {
        return None;
    }
    let words: Vec<String> = label
        .split_whitespace()
        .map(|w| w.trim_end_matches('…').to_ascii_lowercase())
        .collect();
    let first = words.first()?;
    if first != "help" && words.iter().any(|w| w == "settings") {
        return Some(Icon::Settings);
    }
    // "Help on <option>" is the name of the button that shows the Help icon alone.
    COMMON_ACTIONS
        .iter()
        .find(|(action, _)| action == first)
        .map(|(_, icon)| *icon)
}

/// A colour theme in which every dark token differs from the built-in one.
fn other_theme() -> crate::theme_file::ThemeFile {
    let text: String = crate::theme_file::token_names()
        .iter()
        .filter_map(|name| {
            let (r, g, b) = crate::theme_file::parse(b"").ok()?.effective(name)?;
            name.starts_with("dark.").then(|| {
                format!(
                    "{name} = #{:02x}{:02x}{:02x}\n",
                    r ^ 0x5a,
                    g ^ 0x5a,
                    b ^ 0x5a
                )
            })
        })
        .collect();
    crate::theme_file::parse(text.as_bytes()).expect("a full dark theme")
}

fn draw(
    ctx: &egui::Context,
    app: &mut OrionApp,
    clock: &mut f64,
) -> (egui::FullOutput, Vec<DrawnIcon>) {
    *clock += 0.1;
    take_drawn();
    take_drawn_actions();
    let output = frame_at(ctx, app, vec![], *clock);
    let mut drawn = take_drawn();
    drawn.extend(take_drawn_actions());
    (output, drawn)
}

/// UIX-31.1, .2, .4 and .6 on the app itself. On every walked screen state: each button that
/// offers a common action carries that action's symbol; each icon on screen is painted with the
/// one stroke width; no painted text holds an icon glyph; and after the theme's colours change,
/// no icon keeps its old colour. (The theme is fixed to Dark, so the switch is from the built-in
/// colours to another set of colours, as Settings > Theme applies one.)
#[test]
fn test_uix_31_every_screen_draws_standard_icons_in_theme_colours() {
    let mut problems = BTreeSet::new();
    let mut offered = HashSet::new();
    let (mut screens, mut icons) = (0, 0);
    let other = other_theme();
    walk_everything(&mut |name, _dialog, ctx, app, clock| {
        for _ in 0..3 {
            draw(ctx, app, clock);
        }
        let (output, drawn) = draw(ctx, app, clock);
        screens += 1;
        icons += drawn.len();
        // An icon stands without words only where a name is in the tooltip: the help marks,
        // a dock tab's close cross, the search field's glass and the compact toolbar.
        for d in &drawn {
            let bare = [Icon::Help, Icon::Close, Icon::Search].contains(&d.icon);
            if d.label.trim().is_empty() || (!d.label_shown && !bare) {
                problems.insert(format!("{name}: {:?} icon has no label", d.icon));
            }
        }
        // Buttons, and the command palette's rows (a menu inside the window).
        for c in controls(ctx)
            .iter()
            .filter(|c| c.kind == "Button" || c.label.contains("  ·  "))
        {
            let Some(want) = expected_icon(&c.label) else {
                continue;
            };
            offered.insert(format!("{want:?}"));
            // The walk cuts a long control name short.
            let has = |d: &DrawnIcon| d.icon == want && d.label.starts_with(&c.label);
            // A button scrolled out of view is not painted, so it draws no icon.
            if c.rect.is_positive() && ctx.screen_rect().contains_rect(c.rect) {
                let painted = drawn.iter().any(has);
                if !painted {
                    problems.insert(format!("{name}: '{}' lacks {want:?}", c.label));
                }
            }
        }
        for shape in shapes(&output) {
            if let egui::Shape::Text(t) = shape {
                for ch in t.galley.text().chars() {
                    if matches!(u32::from(ch), 0x2300..=0x23FF | 0x2460..=0x2BFF | 0xE000..=0xF8FF | 0x1F000..=0x1FAFF)
                    {
                        problems.insert(format!("{name}: glyph U+{:04X}", u32::from(ch)));
                    }
                }
            }
        }
        let mut before = Vec::new();
        for d in &drawn {
            let marks = marks_in(&output, d.rect);
            for (width, _) in &marks {
                if width.is_some_and(|w| w != ICON_STROKE) {
                    problems.insert(format!("{name}: {:?} stroke {width:?}", d.icon));
                }
            }
            let colours: HashSet<egui::Color32> = marks.iter().map(|(_, c)| *c).collect();
            before.push(colours);
        }
        crate::theme_file::activate(Some(other.clone()));
        ctx.set_visuals(crate::theme_file::visuals(Mode::Dark));
        // A dialog's fade-in and a hover settle before the colours are read.
        draw(ctx, app, clock);
        let (output, switched) = draw(ctx, app, clock);
        for (d, old) in drawn.iter().zip(&before) {
            let now = switched
                .iter()
                .find(|s| s.icon == d.icon && s.label == d.label && s.rect == d.rect);
            let Some(now) = now else { continue };
            for (_, colour) in marks_in(&output, now.rect) {
                if old.contains(&colour) {
                    problems.insert(format!(
                        "{name}: {:?} '{}' kept {colour:?}",
                        d.icon, d.label
                    ));
                }
            }
        }
        crate::theme_file::activate(None);
        ctx.set_visuals(crate::theme_file::visuals(Mode::Dark));
        draw(ctx, app, clock);
    });
    assert!(screens >= 60, "only {screens} screen states walked");
    assert!(
        icons >= screens * 7,
        "only {icons} icons on {screens} states"
    );
    let unseen: Vec<_> = COMMON_ACTIONS
        .iter()
        .filter(|(_, icon)| !offered.contains(&format!("{icon:?}")))
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");
    assert!(unseen.is_empty(), "no walked button offers {unseen:?}");
}

/// UIX-41: a menu item, palette row or banner button keeps its icon in another language.
#[test]
fn test_uix_41_labels_keep_their_icon_in_another_language() {
    let longer = ui_text::longer_language();
    let mut checked = 0;
    for ((_, english), shown) in ui_text::ENGLISH.iter().zip(longer) {
        let icon = crate::widgets::tool_button::action_icon(english);
        if icon.is_some() {
            checked += 1;
            ui_text::with_language(longer, || {
                assert_eq!(
                    crate::widgets::tool_button::action_icon(shown),
                    icon,
                    "{english}"
                );
            });
        }
    }
    assert!(checked > 20, "only {checked} action labels");
}

/// UIX-41: dock panels, options panels and sections, commands and settings keep English keys, and
/// each has a `names.*` entry so another language can name it.
#[test]
fn test_uix_41_panel_and_section_names_are_in_the_language_files() {
    let mut names: Vec<&str> = vec!["3D Viewport", "Model Tree", "Properties", "Log"];
    for row in crate::option_panel::all() {
        names.extend([row.panel.as_str(), row.section.as_str()]);
    }
    for command in crate::keymap::entries() {
        names.extend([command.name, command.group]);
    }
    for setting in crate::app_settings::DEFS {
        names.extend([setting.name, setting.group]);
    }
    let mut missing = std::collections::BTreeSet::new();
    for name in names {
        let found = ui_text::ENGLISH
            .iter()
            .any(|(key, english)| key.starts_with("names.") && *english == name);
        if !found {
            missing.insert(name);
        }
    }
    assert!(
        missing.is_empty(),
        "crates/ui-text/lang/en/names.toml lacks {missing:#?}"
    );
}
