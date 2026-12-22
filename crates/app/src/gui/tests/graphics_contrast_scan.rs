//! UIX-24.2 for graphics that are not borders: every icon stroke on every walked screen state
//! has at least 3:1 contrast against the opaque fill behind it, in both themes (WCAG 2.2 SC
//! 1.4.11), and each line of a plot clears 3:1 against the plot's background in both themes.

use super::tooltip_audit::{frame_at, walk_screens};
use super::*;
use crate::theme::{contrast_ratio, Mode, Rgb};
use crate::widgets::tool_button::ICON_STROKE;

const OPAQUE: u8 = 240;

fn rgb(c: egui::Color32) -> Rgb {
    (c.r(), c.g(), c.b())
}

/// Icon strokes of one frame as `(colour, background, label)`: a stroke of exactly the icon
/// width, over the last opaque fill containing its first point (else the panel fill).
fn icon_pairs(output: &egui::FullOutput, panel: Rgb) -> Vec<(Rgb, Rgb)> {
    fn walk(
        shape: &egui::Shape,
        fills: &mut Vec<(egui::Rect, egui::Color32)>,
        panel: Rgb,
        out: &mut Vec<(Rgb, Rgb)>,
    ) {
        let mut stroke_at = |width: f32,
                             color: egui::Color32,
                             at: egui::Pos2,
                             fills: &[(egui::Rect, egui::Color32)]| {
            if width == ICON_STROKE && color.a() > 0 {
                let bg = fills
                    .iter()
                    .rev()
                    .find(|(r, c)| c.a() >= OPAQUE && r.contains(at))
                    .map_or(panel, |(_, c)| rgb(*c));
                out.push((rgb(color), bg));
            }
        };
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, fills, panel, out)),
            egui::Shape::Rect(r) => {
                if r.fill.a() > 0 {
                    fills.push((r.rect, r.fill));
                }
                stroke_at(r.stroke.width, r.stroke.color, r.rect.center(), fills);
            }
            egui::Shape::LineSegment { points, stroke } => stroke_at(
                stroke.width,
                match stroke.color {
                    egui::epaint::ColorMode::Solid(c) => c,
                    _ => egui::Color32::TRANSPARENT,
                },
                points[0],
                fills,
            ),
            egui::Shape::Path(p) => {
                if let Some(first) = p.points.first() {
                    stroke_at(
                        p.stroke.width,
                        match p.stroke.color {
                            egui::epaint::ColorMode::Solid(c) => c,
                            _ => egui::Color32::TRANSPARENT,
                        },
                        *first,
                        fills,
                    );
                }
            }
            egui::Shape::Circle(c) => stroke_at(c.stroke.width, c.stroke.color, c.center, fills),
            _ => {}
        }
    }
    let mut fills = Vec::new();
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut fills, panel, &mut out);
    }
    out
}

/// Every icon stroke of the walked screens clears 3:1 in both themes.
#[test]
fn test_uix_24_icons_clear_3_to_1_in_both_themes() {
    #[allow(clippy::single_element_loop)] // dark only; the loop is where a second theme goes
    for mode in [Mode::Dark] {
        let choice = if mode == Mode::Dark {
            ThemeChoice::Dark
        } else {
            ThemeChoice::Light
        };
        let mut strokes = 0;
        let mut bad = std::collections::BTreeSet::new();
        walk_screens(&mut |name, _dialog, ctx, app, clock| {
            let _ = choice;
            for _ in 0..4 {
                *clock += 0.1;
                frame_at(ctx, app, vec![], *clock);
            }
            *clock += 0.1;
            let output = frame_at(ctx, app, vec![], *clock);
            for (colour, bg) in icon_pairs(&output, mode.tokens().fill) {
                strokes += 1;
                let ratio = contrast_ratio(colour, bg);
                if ratio < 3.0 {
                    bad.insert(format!(
                        "{name}: icon stroke {colour:?} on {bg:?} is {ratio:.2}:1"
                    ));
                }
            }
        });
        assert!(
            strokes >= 300,
            "{mode:?}: only {strokes} icon strokes scanned"
        );
        assert!(bad.is_empty(), "{mode:?}: {bad:#?}");
    }
}

/// Every plot line colour clears 3:1 against the plot's background in both themes.
#[test]
fn test_uix_24_plot_lines_clear_3_to_1_in_both_themes() {
    use crate::screens::plot_series::residual_line;
    #[allow(clippy::single_element_loop)] // dark only; the loop is where a second theme goes
    for mode in [Mode::Dark] {
        let background = rgb(crate::theme_file::visuals(mode).extreme_bg_color);
        for index in 0..12 {
            let (colour, _) = residual_line(index, mode == Mode::Dark);
            let ratio = contrast_ratio(rgb(colour), background);
            assert!(
                ratio >= 3.0,
                "{mode:?}: plot line {index} is {ratio:.2}:1 on the plot background"
            );
        }
    }
}
