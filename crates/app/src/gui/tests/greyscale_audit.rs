//! UIX-18: colour alone never shows a state. In a grey-scale copy of the workflow bar, the mesh
//! check report and the residual plot a reviewer can still tell every state apart: the bar and
//! the report say each state in words, and the residual plot's lines differ in line style or in
//! lightness (not only hue).

use crate::screens::plot_series::{
    residual_line, MIN_LIGHTNESS_GAP, RESIDUAL_PALETTE_DARK, RESIDUAL_PALETTE_LIGHT,
};

/// Rec. 709 luma of an sRGB colour (what a grey-scale copy shows), 0 to 1.
fn luma(c: egui::Color32) -> f32 {
    0.2126 * f32::from(c.r()) / 255.0
        + 0.7152 * f32::from(c.g()) / 255.0
        + 0.0722 * f32::from(c.b()) / 255.0
}

fn relative_luminance(c: egui::Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

fn contrast(a: egui::Color32, b: egui::Color32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// UIX-18: any two residual lines of the first 12 differ in style, or in lightness by the gap;
/// the lines stand out from the plot's own background (3:1) in both themes.
#[test]
fn test_uix_18_residual_lines_differ_in_style_or_lightness_in_both_themes() {
    use crate::theme::Mode;
    for (dark, mode) in [(true, Mode::Dark), (false, Mode::Light)] {
        let background = crate::theme_file::visuals(mode).extreme_bg_color;
        for i in 0..12 {
            let (colour, style) = residual_line(i, dark);
            assert!(
                contrast(colour, background) >= 3.0,
                "line {i} ({dark}): {colour:?} on {background:?} is {:.2}:1",
                contrast(colour, background)
            );
            for j in (i + 1)..12 {
                let (other, other_style) = residual_line(j, dark);
                let same_style =
                    std::mem::discriminant(&style) == std::mem::discriminant(&other_style);
                if same_style {
                    assert!(
                        (luma(colour) - luma(other)).abs() >= MIN_LIGHTNESS_GAP,
                        "lines {i} and {j} ({dark}) share a style and are {:.3} apart in a grey-scale copy",
                        (luma(colour) - luma(other)).abs()
                    );
                }
            }
        }
    }
    assert_eq!(RESIDUAL_PALETTE_DARK.len(), RESIDUAL_PALETTE_LIGHT.len());
}

/// UIX-18: the residual plot really draws its lines with `residual_line`, and names each line.
#[test]
fn test_uix_18_the_residual_plot_uses_the_grey_scale_safe_lines_and_names_each() {
    let source = include_str!("../../screens/run_monitoring.rs");
    assert!(source.contains("plot_series::residual_line(i, dark)"));
    assert!(
        source.contains("plot_series::residual_markers(&log, i, dark)"),
        "each residual line carries its marker shape"
    );
    assert!(
        source.contains("plot_series::line_key(ui, i, dark)"),
        "each field's name has its line's key beside it"
    );
    assert!(
        source.contains(".name(field)"),
        "each residual line carries its name"
    );
}

/// UIX-18: every state of a workflow step has its own words, and none is a colour name.
#[test]
fn test_uix_18_each_workflow_step_state_has_its_own_words() {
    use crate::workflow_state::StepState::*;
    let labels = [NotStarted, InProgress, Complete, HasErrors, Stopped].map(|s| s.label());
    for (i, a) in labels.iter().enumerate() {
        assert!(!a.is_empty());
        for colour in ["red", "green", "amber", "yellow", "grey", "gray"] {
            assert!(!a.contains(colour), "{a:?} names a colour");
        }
        for b in &labels[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

/// UIX-18: the mesh check report says each check's state as the word Pass or Fail (the colour
/// only repeats it): the status column's strings are the same text in every state.
#[test]
fn test_uix_18_the_mesh_check_report_says_pass_or_fail_in_words() {
    let source = include_str!("../../screens/mesh_workspace.rs");
    for word in ["\"Pass\"", "\"Fail\"", "\"Pass (advisory)\""] {
        assert!(source.contains(word), "the report has no {word} text");
    }
}

/// UIX-18: the first four residual lines carry four different marker shapes (what tells them
/// apart in a grey-scale copy besides their lightness), spread along each line and staggered
/// so two lines' markers do not coincide.
#[test]
fn test_uix_18_residual_markers_differ_in_shape_and_are_staggered() {
    use crate::screens::plot_series::{residual_marker, RESIDUAL_MARKERS};
    let shapes: std::collections::BTreeSet<String> = (0..4)
        .map(|i| format!("{:?}", residual_marker(i)))
        .collect();
    assert_eq!(shapes.len(), 4, "{shapes:?}");
    let points: Vec<[f64; 2]> = (0..100).map(|i| [i as f64, -(i as f64)]).collect();
    let at = |i: usize| crate::screens::plot_series::residual_marker_points(&points, i);
    for i in 0..4 {
        assert_eq!(at(i).len(), RESIDUAL_MARKERS);
        for j in (i + 1)..4 {
            assert!(
                at(i).iter().all(|p| !at(j).contains(p)),
                "lines {i} and {j}"
            );
        }
    }
}
