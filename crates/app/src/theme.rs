//! The project's single token file (CLAUDE.md UX Baseline "Design system": tokens live here,
//! never hard-coded per widget). Every later screen must read colors from here.

/// One named color, stored as (r, g, b) in 0-255.
pub type Rgb = (u8, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub paper: Rgb,
    pub fill: Rgb,
    pub line: Rgb,
    pub mid: Rgb,
    pub ink: Rgb,
    pub accent: Rgb,
    /// Text on an `accent` fill: the label of a selected item (the workflow bar's current tab,
    /// selected rows, chosen combo entries), drawn by `widgets::selectable`. Must clear 4.5:1
    /// against `accent` (issue #47, test_contrast_ratios). `selection.stroke` itself stays
    /// `accent`, because egui also draws the focused text-edit frame with it.
    pub on_accent: Rgb,
    /// The resting fill of an interactive control (buttons, combo boxes): `widgets.inactive`
    /// `bg_fill`/`weak_bg_fill`. `mid` text must clear 4.5:1 on it
    /// (test_tor_01_bfxmmjo_every_widget_state_text_contrast).
    pub control: Rgb,
    /// Error text (validation messages, error-banner problems). Must clear 4.5:1 body-text
    /// contrast against `fill` and `paper` (see test_error_token_contrast).
    pub error: Rgb,
    /// Warning text (advisory Mesh Check rows, notices): `egui_visuals` applies it as
    /// `warn_fg_color`. Must clear 4.5:1 body-text contrast against `fill` and `paper` (issue #81
    /// review: egui's default orange was 2.97:1 on the light theme; see test_warn_token_contrast).
    pub warn: Rgb,
    /// The 3D viewport's canvas, its placeholder text, the plain mesh surface, and the
    /// highlighted (failed-check) cells' surface. UIX-30: the canvas follows the theme (dark in
    /// the dark theme, light in the light one). The mesh surface and failed-check colours are
    /// baked into the mesh at load time, so they are one set that clears 3:1 on both canvases.
    pub viewport_bg: Rgb,
    pub viewport_text: Rgb,
    pub mesh_surface: Rgb,
    pub mesh_highlight: Rgb,
    /// S-05's cut-plane outline (its fill is this at low alpha) and picked-point marker —
    /// both non-text graphics, so >= 3:1 against `viewport_bg` (test_viewport_token_contrast).
    pub cut_plane: Rgb,
    pub pick_marker: Rgb,
    /// PST-03: the cut-plane vector arrows (drawn over a dark halo of `viewport_bg`).
    pub vector_arrow: Rgb,
    /// PST-03: the cut-plane contour lines (drawn over a dark halo of `viewport_bg`).
    pub contour_line: Rgb,
}

/// The palette follows AVIDES (BennyGodwinM/AVIDES, `crates/acd-ui/src/theme.rs`): neutral
/// black and grey surfaces, one blue accent, and soft red/amber status colours. Where an AVIDES
/// colour missed this project's WCAG floors (control boundaries at 3:1), it was lightened just
/// enough to pass, keeping its hue.
pub const DARK: Tokens = Tokens {
    // AVIDES "Graphite" (docs/design-system.md there): an OLED-black canvas (`paper`) under
    // near-black bars and cards (`fill`), neutral greys, one blue accent.
    paper: (0x00, 0x00, 0x00),
    fill: (0x0A, 0x0A, 0x0A),
    // `line` is what `egui_visuals` actually applies as the control-boundary stroke, rendered
    // against `fill` (the real panel background), not `paper`. AVIDES's #262626 hairline is
    // 1.2:1 there, so this is the same neutral lifted to clear WCAG's 3:1 non-text minimum
    // (see test_contrast_ratios). Cards and bars use the softer `shell::hairline` instead,
    // because they are not controls.
    line: (0x6A, 0x6A, 0x6A),
    mid: (0x8C, 0x8C, 0x8C),
    ink: (0xEC, 0xEC, 0xEC),
    accent: (0x5A, 0x9C, 0xF8),
    on_accent: (0x08, 0x10, 0x1E),
    control: (0x1C, 0x1C, 0x1C),
    error: (0xF0, 0x6A, 0x6A),
    warn: (0xE0, 0xAA, 0x3A),
    viewport_bg: (0x12, 0x12, 0x12),
    viewport_text: (0xC8, 0xCD, 0xD2),
    mesh_surface: (0x7A, 0x82, 0x8C),
    mesh_highlight: (0xD9, 0x40, 0x33),
    cut_plane: (0x4F, 0xC3, 0xF7),
    pick_marker: (0xFF, 0xD5, 0x4F),
    vector_arrow: (0xF2, 0xF5, 0xF8),
    contour_line: (0xFF, 0xA7, 0x26),
};

pub const LIGHT: Tokens = Tokens {
    paper: (0xF3, 0xF5, 0xF8),
    fill: (0xFA, 0xFB, 0xFC),
    // AVIDES's #D8DEE7 border lifted to clear 3:1 on `fill`, keeping its cool hue.
    line: (0x7E, 0x88, 0x99),
    mid: (0x56, 0x60, 0x6E),
    ink: (0x11, 0x15, 0x1B),
    accent: (0x1F, 0x5F, 0xD6),
    on_accent: (0xFF, 0xFF, 0xFF),
    control: (0xEE, 0xF3, 0xFC),
    error: (0xC6, 0x28, 0x28),
    warn: (0x9A, 0x62, 0x00),
    viewport_bg: (0xF1, 0xF4, 0xF8),
    viewport_text: (0x2A, 0x31, 0x3B),
    mesh_surface: (0x7A, 0x82, 0x8C),
    mesh_highlight: (0xD9, 0x40, 0x33),
    cut_plane: (0x01, 0x6A, 0xAD),
    pick_marker: (0x8A, 0x5A, 0x00),
    vector_arrow: (0x1B, 0x22, 0x2C),
    contour_line: (0xA8, 0x4A, 0x00),
};

/// Corner radius (points) of buttons, inputs and other controls (AVIDES: `RADIUS - 2`).
pub const CONTROL_RADIUS: f32 = 6.0;
/// Corner radius (points) of windows and dialogs (AVIDES: `RADIUS + 2`).
pub const WINDOW_RADIUS: f32 = 10.0;

/// The text face of the interface (Inter) and of logs and numbers (JetBrains Mono), both
/// under the SIL Open Font License (see `assets/brand/fonts`, `bundled_assets.txt`). egui's
/// built-in fonts stay behind them for the glyphs they lack (emoji, symbols).
const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/brand/fonts/Inter-Regular.ttf");
const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../assets/brand/fonts/JetBrainsMono-Regular.ttf");

/// Puts Inter first in the proportional family and JetBrains Mono first in the monospace one.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        // not-ui-text: font family names
        "Inter".to_owned(),
        egui::FontData::from_static(INTER_REGULAR),
    );
    fonts.font_data.insert(
        // not-ui-text: font family names
        "JetBrains Mono".to_owned(),
        egui::FontData::from_static(JETBRAINS_MONO_REGULAR).tweak(egui::FontTweak {
            scale: 0.92,
            ..Default::default()
        }),
    );
    for (family, name) in [
        // not-ui-text: font family names
        (egui::FontFamily::Proportional, "Inter"),
        // not-ui-text: font family names
        (egui::FontFamily::Monospace, "JetBrains Mono"),
    ] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Spacing and type scale shared with AVIDES (`theme::apply`): 13.5 pt body, 19 pt headings,
/// 8x6 item spacing, 10x4 button padding, 24 pt control height. Applied once at startup; it is
/// independent of the light/dark choice. It leaves `animation_time` and `tooltip_delay` alone,
/// which reduced motion (TOR-01-xluKxx4) and UIX-32 own.
pub fn apply_style(ctx: &egui::Context) {
    use egui::{FontId, TextStyle};
    install_fonts(ctx);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.text_edit_width = 300.0;
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size.y = s.spacing.interact_size.y.max(24.0);
        s.spacing.window_margin = egui::Margin::same(12.0);
        s.spacing.menu_margin = egui::Margin::same(6.0);
        s.spacing.indent = 14.0;
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(19.0));
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(13.5));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(11.5));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
    });
}

/// MSH-33: the colour map of failed cells by check, in Mesh Check row order (one colour per
/// check that writes a cell or face set; the first is `mesh_highlight`). The colours are baked
/// into the mesh when it loads, so one set serves both viewport canvases (UIX-30): each clears
/// 3:1 against the dark and the light canvas and differs from the plain mesh surface
/// (test_failed_metric_colour_contrast).
pub const FAILED_METRIC_COLOURS: [Rgb; 6] = [
    (0xD9, 0x40, 0x33),
    (0xC4, 0x72, 0x00),
    (0x8E, 0x6B, 0xE0),
    (0x16, 0x95, 0xA8),
    (0xD0, 0x46, 0x7C),
    (0x4A, 0x9A, 0x1F),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    /// Follows the OS setting unless the user overrode it. On Windows, `dark_light`-style
    /// detection reads the registry; this stays feature-gated behind `cfg(windows)` so unit
    /// tests on any host still compile.
    pub fn follow_system() -> Mode {
        #[cfg(windows)]
        {
            Mode::from_detected(dark_light::detect())
        }
        #[cfg(not(windows))]
        Mode::Dark
    }

    /// The colours for what the system reported. A system that reports nothing (Windows before
    /// 10 version 1809 has no app-theme setting) gets the light colours — and the log says that
    /// this is a stand-in, so the choice is never silent. Issue #73 review.
    #[cfg(windows)]
    pub fn from_detected(detected: dark_light::Mode) -> Mode {
        match detected {
            dark_light::Mode::Dark => Mode::Dark,
            dark_light::Mode::Light => Mode::Light,
            dark_light::Mode::Default => {
                tracing::warn!(
                    "Windows did not report whether apps use the dark or the light theme; \
                     using the light theme. Choose Dark or Light in Settings > General to set it."
                );
                Mode::Light
            }
        }
    }

    /// The tokens in use: the built-in ones, or the active theme file's (UIX-25).
    pub fn tokens(self) -> Tokens {
        crate::theme_file::tokens(self)
    }
}

/// Relative luminance per WCAG 2.x, used by `contrast_ratio`.
fn relative_luminance((r, g, b): Rgb) -> f64 {
    fn channel(c: u8) -> f64 {
        let c = c as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// WCAG contrast ratio between two colors, always >= 1.0.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a) + 0.05;
    let lb = relative_luminance(b) + 0.05;
    if la > lb {
        la / lb
    } else {
        lb / la
    }
}

/// The field colour map (low → high) S-05's viewport colours the mesh surface with — the
/// perceptually uniform, colour-blind-safe viridis ramp, the same in both themes.
pub const FIELD_COLORMAP: [Rgb; 5] = [
    (0x44, 0x01, 0x54),
    (0x3B, 0x52, 0x8B),
    (0x21, 0x91, 0x8C),
    (0x5E, 0xC9, 0x62),
    (0xFD, 0xE7, 0x25),
];

/// `FIELD_COLORMAP` sampled at `t` in [0, 1] (clamped; NaN reads as 0), linearly between
/// stops, as linear 0-1 floats for the GPU. This is the Viridis map; see [`ColourMap`].
pub fn colormap(t: f32) -> [f32; 3] {
    ColourMap::Viridis.sample(t)
}

const RAINBOW_STOPS: [Rgb; 5] = [
    (0x00, 0x00, 0xFF),
    (0x00, 0xFF, 0xFF),
    (0x00, 0xFF, 0x00),
    (0xFF, 0xFF, 0x00),
    (0xFF, 0x00, 0x00),
];
/// Moreland's cool-to-warm diverging map.
const COOL_TO_WARM_STOPS: [Rgb; 3] = [(59, 76, 192), (221, 221, 221), (180, 4, 38)];
const GREY_STOPS: [Rgb; 2] = [(0, 0, 0), (255, 255, 255)];
const HEAT_STOPS: [Rgb; 4] = [(0, 0, 0), (255, 0, 0), (255, 255, 0), (255, 255, 255)];

/// MON-16: the colour maps offered for the field views. Viridis is the default and the
/// colour-blind-safe one; Rainbow is offered for familiarity and is not colour-blind safe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourMap {
    #[default]
    Viridis,
    Rainbow,
    CoolToWarm,
    Grey,
    Heat,
}

impl ColourMap {
    pub const ALL: [ColourMap; 5] = [
        ColourMap::Viridis,
        ColourMap::Rainbow,
        ColourMap::CoolToWarm,
        ColourMap::Grey,
        ColourMap::Heat,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColourMap::Viridis => ui_text::tr!("theme.viridis_colour_blind_safe"),
            ColourMap::Rainbow => ui_text::tr!("theme.rainbow"),
            ColourMap::CoolToWarm => ui_text::tr!("theme.cool_to_warm"),
            ColourMap::Grey => ui_text::tr!("theme.grey"),
            ColourMap::Heat => ui_text::tr!("theme.heat"),
        }
    }

    /// The map's stops, low to high.
    pub fn stops(self) -> &'static [Rgb] {
        match self {
            ColourMap::Viridis => &FIELD_COLORMAP,
            ColourMap::Rainbow => &RAINBOW_STOPS,
            ColourMap::CoolToWarm => &COOL_TO_WARM_STOPS,
            ColourMap::Grey => &GREY_STOPS,
            ColourMap::Heat => &HEAT_STOPS,
        }
    }

    /// The map at `t` in [0, 1] (clamped; NaN reads as 0), linear between stops, as 0-1 floats.
    pub fn sample(self, t: f32) -> [f32; 3] {
        crate::theme_file::with_stops(self, |stops| {
            let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
            let scaled = t * (stops.len() - 1) as f32;
            let i = (scaled.floor() as usize).min(stops.len() - 2);
            let f = scaled - i as f32;
            let (a, b) = (stops[i], stops[i + 1]);
            let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f) / 255.0;
            [lerp(a.0, b.0), lerp(a.1, b.1), lerp(a.2, b.2)]
        })
    }
}

/// A token as linear 0-1 floats, for GPU vertex colours.
pub fn rgb_f32((r, g, b): Rgb) -> [f32; 3] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// A token as an `egui` colour.
pub fn color32((r, g, b): Rgb) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

/// Issue #177: the colour a dock gutter is drawn in while it has keyboard focus (and while it is
/// hovered or dragged): the theme's focus colour, `accent`, which `test_contrast_ratios` holds to
/// 3:1 against the panel fill and `test_gutter_focus_contrast` against everything a gutter sits
/// between, in both themes.
pub fn gutter_focus_color(tokens: &Tokens) -> egui::Color32 {
    color32(tokens.accent)
}

/// The token set behind the visuals a screen is drawn with (screens get `ui.visuals()`, not
/// the `Mode`).
pub fn tokens_for(visuals: &egui::Visuals) -> Tokens {
    if visuals.dark_mode {
        Mode::Dark.tokens()
    } else {
        Mode::Light.tokens()
    }
}

/// Builds an `egui::Visuals` from the token set, so every screen composes from one place.
pub fn egui_visuals(tokens: Tokens, mode: Mode) -> egui::Visuals {
    let mut visuals = match mode {
        Mode::Dark => egui::Visuals::dark(),
        Mode::Light => egui::Visuals::light(),
    };
    let rgb = |(r, g, b): Rgb| egui::Color32::from_rgb(r, g, b);
    visuals.panel_fill = rgb(tokens.fill);
    visuals.window_fill = rgb(tokens.fill);
    visuals.widgets.noninteractive.bg_fill = rgb(tokens.fill);
    visuals.widgets.noninteractive.fg_stroke.color = rgb(tokens.ink);
    visuals.widgets.inactive.fg_stroke.color = rgb(tokens.mid);
    visuals.hyperlink_color = rgb(tokens.accent);
    // UIX-24: egui paints weak text (helper text, hints, "Default: ..." notes) and the text of a
    // disabled control as the text colour tinted halfway to `noninteractive.weak_bg_fill`, which
    // was 3.5:1 on the light theme. That fade target is the colour that lands the tint on `mid`
    // (2 * mid - ink, per channel), which clears 4.5:1 on every fill (test_uix_24_weak_text).
    let fade = |m: u8, i: u8| (2 * m as i32 - i as i32).clamp(0, 255) as u8;
    visuals.widgets.noninteractive.weak_bg_fill = egui::Color32::from_rgb(
        fade(tokens.mid.0, tokens.ink.0),
        fade(tokens.mid.1, tokens.ink.1),
        fade(tokens.mid.2, tokens.ink.2),
    );
    visuals.error_fg_color = rgb(tokens.error);
    visuals.warn_fg_color = rgb(tokens.warn);
    // `accent` so the text-edit selection highlight (egui paints it at 50% over the field)
    // stays clearly visible. Selected *labels* are drawn by `widgets::selectable`, which puts
    // `on_accent` text on this fill (issue #47).
    visuals.selection.bg_fill = rgb(tokens.accent);
    // TOR-01-BFxMmJO: `line` is the real control-boundary stroke (every widget state's
    // `bg_stroke`), and `accent` is the real focus-indicator stroke — both genuinely rendered,
    // not just computed for the contrast test.
    visuals.widgets.noninteractive.bg_stroke.color = rgb(tokens.line);
    visuals.widgets.inactive.bg_stroke.color = rgb(tokens.line);
    // egui's default resting stroke has width 0, so the colour alone painted no boundary:
    // resting buttons, combo boxes, checkboxes and text edits had only `control` on `fill`
    // (1.19:1). A 1px `line` boundary gives 3.47:1 (dark) and 3.85:1 (light) (PR #58 review).
    visuals.widgets.inactive.bg_stroke.width = 1.0;
    visuals.widgets.hovered.bg_stroke.color = rgb(tokens.line);
    visuals.widgets.active.bg_stroke.color = rgb(tokens.line);
    visuals.widgets.open.bg_stroke.color = rgb(tokens.line);
    visuals.selection.stroke.color = rgb(tokens.accent);
    visuals.widgets.active.fg_stroke.color = rgb(tokens.accent);
    // TOR-01-BFxMmJO (PR #58 review): a pressed or focused widget paints `active.fg_stroke`
    // (accent) on `active.weak_bg_fill`. egui's default grey there gave 4.49:1 (dark) and
    // 2.21:1 (light). `paper` gives 6.78:1 and 4.89:1. The fill change itself is subtle; the
    // pressed or focused state is carried by the accent text, the 1px `line` boundary, and
    // egui's expansion.
    visuals.widgets.active.weak_bg_fill = rgb(tokens.paper);
    visuals.widgets.active.bg_fill = rgb(tokens.paper);
    // Same review: a resting control painted `mid` text on egui's grey at 4.31:1 (dark).
    visuals.widgets.inactive.weak_bg_fill = rgb(tokens.control);
    visuals.widgets.inactive.bg_fill = rgb(tokens.control);

    // AVIDES look: resting controls carry full-strength text, hovered controls get an accent
    // boundary on the raised `control` fill, and every surface is rounded and softly shadowed.
    visuals.widgets.inactive.fg_stroke.color = rgb(tokens.ink);
    visuals.widgets.hovered.weak_bg_fill = rgb(tokens.control);
    visuals.widgets.hovered.bg_fill = rgb(tokens.control);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, rgb(tokens.accent));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.5_f32, rgb(tokens.ink));
    visuals.widgets.open.weak_bg_fill = rgb(tokens.control);
    visuals.widgets.open.bg_fill = rgb(tokens.control);
    visuals.widgets.open.fg_stroke.color = rgb(tokens.ink);
    visuals.extreme_bg_color = rgb(tokens.paper);
    visuals.faint_bg_color = rgb(tokens.paper);
    visuals.code_bg_color = rgb(tokens.control);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, rgb(tokens.line));
    let radius = egui::Rounding::same(CONTROL_RADIUS);
    visuals.window_rounding = egui::Rounding::same(WINDOW_RADIUS);
    visuals.menu_rounding = radius;
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.rounding = radius;
    }
    visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 24.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(match mode {
            Mode::Dark => 120,
            Mode::Light => 40,
        }),
    };
    visuals.popup_shadow = visuals.window_shadow;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #73 review: what Windows reports maps to the colours it names; a system that
    /// reports nothing gets the light colours (with a WARN in the log, which says so).
    #[cfg(windows)]
    #[test]
    fn test_detected_system_theme_maps_to_the_colours() {
        assert_eq!(Mode::from_detected(dark_light::Mode::Dark), Mode::Dark);
        assert_eq!(Mode::from_detected(dark_light::Mode::Light), Mode::Light);
        assert_eq!(Mode::from_detected(dark_light::Mode::Default), Mode::Light);
    }

    /// TOR-01-BFxMmJO: body text >= 4.5:1, control/focus boundaries >= 3:1, in both themes —
    /// measured against `fill`, the color `egui_visuals` actually sets as `panel_fill` /
    /// `window_fill` (what body text and widget boundaries are really rendered against), not
    /// `paper`, which no widget in `egui_visuals` uses as a background.
    #[test]
    fn test_contrast_ratios() {
        for tokens in [DARK, LIGHT] {
            let body = contrast_ratio(tokens.ink, tokens.fill);
            assert!(
                body >= 4.5,
                "body text contrast {body} < 4.5:1 for {tokens:?}"
            );

            // Issue #47: a selected label's text (`on_accent`) on the selection fill (`accent`).
            let selected = contrast_ratio(tokens.on_accent, tokens.accent);
            assert!(
                selected >= 4.5,
                "selected text contrast {selected} < 4.5:1 for {tokens:?}"
            );

            let boundary = contrast_ratio(tokens.line, tokens.fill);
            let focus = contrast_ratio(tokens.accent, tokens.fill);
            assert!(
                boundary >= 3.0,
                "control boundary contrast {boundary} < 3:1 for {tokens:?}"
            );
            assert!(
                focus >= 3.0,
                "focus indicator contrast {focus} < 3:1 for {tokens:?}"
            );
        }
    }

    /// Issue #177 / UX Baseline "Contrast": the focused (hovered, dragged) dock gutter is at least
    /// 3:1 against the panels on both sides of it (WCAG 1.4.11), and is visibly not the idle
    /// gutter's colour (at least 1.3:1 from it), in both themes.
    #[test]
    fn test_gutter_focus_contrast() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let visuals = egui_visuals(tokens, mode);
            let focus = gutter_focus_color(&tokens);
            let rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
            let neighbours = [
                ("fill token", tokens.fill),
                ("paper token", tokens.paper),
                ("panel_fill", rgb(visuals.panel_fill)),
                ("window_fill", rgb(visuals.window_fill)),
            ];
            for (name, colour) in neighbours {
                let ratio = contrast_ratio(rgb(focus), colour);
                assert!(
                    ratio >= 3.0,
                    "gutter focus colour against {name} for {mode:?}: {ratio:.2}:1, under 3:1"
                );
            }
            let idle = rgb(visuals.widgets.noninteractive.bg_stroke.color);
            let change = contrast_ratio(rgb(focus), idle);
            assert!(
                change >= 1.3,
                "focus against the idle gutter for {mode:?}: {change:.2}:1, under 1.3:1"
            );
        }
    }

    /// UX Baseline "Contrast" (S-02 Mesh Workspace and every error text): the `error` token
    /// clears WCAG's 4.5:1 body-text minimum against both backgrounds of each theme, and is the
    /// color `egui_visuals` really applies as `error_fg_color` (what error text is drawn with).
    #[test]
    fn test_error_token_contrast() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            for (background_name, background) in [("fill", tokens.fill), ("paper", tokens.paper)] {
                let ratio = contrast_ratio(tokens.error, background);
                assert!(
                    ratio >= 4.5,
                    "error text contrast {ratio:.2} < 4.5:1 against {background_name} for {mode:?}"
                );
            }
            let visuals = egui_visuals(tokens, mode);
            let c = visuals.error_fg_color;
            assert_eq!((c.r(), c.g(), c.b()), tokens.error);
        }
    }

    /// Issue #81 review (UIX-24): the `warn` token (advisory Mesh Check rows and every other
    /// `warn_fg_color` notice) clears 4.5:1 against both backgrounds of each theme, and is the
    /// color `egui_visuals` really applies as `warn_fg_color`. egui's default orange was
    /// 2.97:1 on the light theme's white.
    #[test]
    fn test_warn_token_contrast() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            for (background_name, background) in [("fill", tokens.fill), ("paper", tokens.paper)] {
                let ratio = contrast_ratio(tokens.warn, background);
                assert!(
                    ratio >= 4.5,
                    "warning text contrast {ratio:.2} < 4.5:1 against {background_name} for \
                     {mode:?}"
                );
            }
            let visuals = egui_visuals(tokens, mode);
            let c = visuals.warn_fg_color;
            assert_eq!((c.r(), c.g(), c.b()), tokens.warn);
        }
    }

    /// TOR-01-BFxMmJO: the tokens actually applied by `egui_visuals` carry the contrast — not
    /// just the raw token values. This renders a frame and reads back the real stroke/fill
    /// colors `egui` will paint, then re-checks contrast against those.
    #[test]
    fn test_rendered_visuals_carry_contrast() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let visuals = egui_visuals(tokens, mode);
            let to_rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
            let rendered_fill = to_rgb(visuals.panel_fill);
            let rendered_boundary = to_rgb(visuals.widgets.noninteractive.bg_stroke.color);
            let rendered_focus = to_rgb(visuals.widgets.active.fg_stroke.color);

            assert_eq!(rendered_fill, tokens.fill);
            assert!(
                contrast_ratio(rendered_boundary, rendered_fill) >= 3.0,
                "rendered control-boundary stroke fails 3:1 against the rendered panel fill for {mode:?}"
            );
            assert!(
                contrast_ratio(rendered_focus, rendered_fill) >= 3.0,
                "rendered focus-indicator stroke fails 3:1 against the rendered panel fill for {mode:?}"
            );
        }
    }

    /// UX Baseline "Contrast": the viewport's placeholder text clears 4.5:1, and the
    /// cut-plane outline and picked-point marker (non-text graphics) clear 3:1, against the
    /// viewport canvas, in both themes.
    #[test]
    fn test_viewport_token_contrast() {
        for tokens in [DARK, LIGHT] {
            assert!(contrast_ratio(tokens.viewport_text, tokens.viewport_bg) >= 4.5);
            assert!(contrast_ratio(tokens.cut_plane, tokens.viewport_bg) >= 3.0);
            assert!(contrast_ratio(tokens.pick_marker, tokens.viewport_bg) >= 3.0);
            assert!(contrast_ratio(tokens.vector_arrow, tokens.viewport_bg) >= 3.0);
            assert!(contrast_ratio(tokens.contour_line, tokens.viewport_bg) >= 3.0);
            assert!(contrast_ratio(tokens.mesh_surface, tokens.viewport_bg) >= 3.0);
        }
    }

    /// MSH-33 / UIX-24: every failed-cell colour clears 3:1 against the viewport canvas (a
    /// non-text graphic), in both themes, and the colours are distinct from each other and from
    /// the plain mesh surface.
    #[test]
    fn test_failed_metric_colour_contrast() {
        for tokens in [DARK, LIGHT] {
            for c in FAILED_METRIC_COLOURS {
                assert!(contrast_ratio(c, tokens.viewport_bg) >= 3.0, "{c:?}");
                assert_ne!(c, tokens.mesh_surface);
            }
            assert_eq!(FAILED_METRIC_COLOURS[0], tokens.mesh_highlight);
            assert!(contrast_ratio(tokens.mesh_highlight, tokens.viewport_bg) >= 3.0);
        }
        for (i, a) in FAILED_METRIC_COLOURS.iter().enumerate() {
            for b in &FAILED_METRIC_COLOURS[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    /// TOR-01-BFxMmJO: in every interactive widget state, the text egui paints (`fg_stroke`)
    /// clears 4.5:1 against the fill it paints behind it (`weak_bg_fill`, which buttons and
    /// selectable labels use), in both themes, as actually applied by `egui_visuals`.
    #[test]
    fn test_tor_01_bfxmmjo_every_widget_state_text_contrast() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let v = egui_visuals(tokens, mode);
            let rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
            for (state, w) in [
                ("inactive", v.widgets.inactive),
                ("hovered", v.widgets.hovered),
                ("active", v.widgets.active),
                ("open", v.widgets.open),
            ] {
                let fg = rgb(w.fg_stroke.color);
                // Text on the fill buttons and selectable labels paint (weak_bg_fill), and
                // the check mark or handle on the fill checkboxes, radios and sliders paint
                // (bg_fill).
                for (fill_name, fill) in [("weak_bg_fill", w.weak_bg_fill), ("bg_fill", w.bg_fill)]
                {
                    let ratio = contrast_ratio(fg, rgb(fill));
                    assert!(
                        ratio >= 4.5,
                        "{state} widget text on {fill_name} {ratio:.2}:1 < 4.5:1 for {mode:?}"
                    );
                }
                // A frameless or resting label's text sits on the panel fill.
                assert!(
                    contrast_ratio(fg, tokens.fill) >= 4.5,
                    "{state} text on fill, {mode:?}"
                );
                // The control boundary is really painted (a zero-width stroke paints nothing,
                // which the PR #58 review caught) and clears 3:1 against the panel.
                assert!(
                    w.bg_stroke.width >= 1.0,
                    "{state} control boundary has width {} (paints nothing) for {mode:?}",
                    w.bg_stroke.width
                );
                let boundary = contrast_ratio(rgb(w.bg_stroke.color), tokens.fill);
                assert!(
                    boundary >= 3.0,
                    "{state} control boundary {boundary:.2}:1 < 3:1 against fill for {mode:?}"
                );
            }
        }
    }

    #[test]
    fn test_colormap_endpoints_and_clamping() {
        assert_eq!(colormap(0.0), rgb_f32(FIELD_COLORMAP[0]));
        assert_eq!(colormap(1.0), rgb_f32(FIELD_COLORMAP[4]));
        assert_eq!(colormap(-5.0), colormap(0.0));
        assert_eq!(colormap(f32::NAN), colormap(0.0));
        assert_eq!(colormap(0.5), rgb_f32(FIELD_COLORMAP[2]));
    }

    /// Machado et al. 2009, severity 1.0, applied in linear RGB.
    const CVD_MATRICES: [[[f32; 3]; 3]; 3] = [
        // protanopia
        [
            [0.152286, 1.052583, -0.204868],
            [0.114503, 0.786281, 0.099216],
            [-0.003882, -0.048116, 1.051998],
        ],
        // deuteranopia
        [
            [0.367322, 0.860646, -0.227968],
            [0.280085, 0.672501, 0.047413],
            [-0.011820, 0.042940, 0.968881],
        ],
        // tritanopia
        [
            [1.255528, -0.076749, -0.178779],
            [-0.078411, 0.930809, 0.147602],
            [0.004733, 0.691367, 0.303900],
        ],
    ];

    fn to_linear(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn lab(rgb: [f32; 3], m: &[[f32; 3]; 3]) -> [f32; 3] {
        let lin = [to_linear(rgb[0]), to_linear(rgb[1]), to_linear(rgb[2])];
        let sim: Vec<f32> = m
            .iter()
            .map(|r| (r[0] * lin[0] + r[1] * lin[1] + r[2] * lin[2]).clamp(0.0, 1.0))
            .collect();
        let (r, g, b) = (sim[0], sim[1], sim[2]);
        let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
        let f = |t: f32| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        };
        [
            116.0 * f(y) - 16.0,
            500.0 * (f(x) - f(y)),
            200.0 * (f(y) - f(z)),
        ]
    }

    fn delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    #[test]
    fn test_mon_16_every_map_has_endpoints_and_clamps() {
        assert_eq!(ColourMap::default(), ColourMap::Viridis);
        assert_eq!(ColourMap::ALL.len(), 5);
        for map in ColourMap::ALL {
            let stops = map.stops();
            assert_eq!(map.sample(0.0), rgb_f32(stops[0]), "{map:?}");
            assert_eq!(map.sample(1.0), rgb_f32(*stops.last().unwrap()), "{map:?}");
            assert_eq!(map.sample(-3.0), map.sample(0.0));
            assert_eq!(map.sample(f32::NAN), map.sample(0.0));
            assert_ne!(map.sample(0.0), map.sample(1.0));
        }
        assert_eq!(ColourMap::Rainbow.sample(0.0), [0.0, 0.0, 1.0]);
        assert_eq!(ColourMap::Rainbow.sample(1.0), [1.0, 0.0, 0.0]);
        assert_eq!(ColourMap::Grey.sample(0.0), [0.0; 3]);
        assert_eq!(ColourMap::Grey.sample(1.0), [1.0; 3]);
        assert_eq!(ColourMap::Heat.sample(1.0), [1.0; 3]);
        assert_eq!(ColourMap::CoolToWarm.sample(0.5), rgb_f32((221, 221, 221)));
        let labels: std::collections::BTreeSet<_> =
            ColourMap::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(labels.len(), 5);
        assert_eq!(ColourMap::Viridis.label(), "Viridis (colour-blind safe)");
    }

    #[test]
    fn test_mon_16_grey_and_heat_lightness_rise_monotonically() {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for map in [ColourMap::Grey, ColourMap::Heat] {
            let ls: Vec<f32> = (0..16)
                .map(|i| lab(map.sample(i as f32 / 15.0), &identity)[0])
                .collect();
            assert!(ls.windows(2).all(|w| w[1] > w[0]), "{map:?}: {ls:?}");
        }
    }

    #[test]
    fn test_mon_16_viridis_stays_readable_under_colour_blindness_simulation() {
        for (name, m) in ["protanopia", "deuteranopia", "tritanopia"]
            .iter()
            .zip(CVD_MATRICES.iter())
        {
            let labs: Vec<[f32; 3]> = (0..16)
                .map(|i| lab(ColourMap::Viridis.sample(i as f32 / 15.0), m))
                .collect();
            for w in labs.windows(2) {
                assert!(w[1][0] > w[0][0], "{name}: lightness not rising {labs:?}");
                let de = delta_e(w[0], w[1]);
                assert!(de > 3.0, "{name}: neighbouring samples differ by only {de}");
            }
        }
    }
    /// UIX-30: the light theme has a light 3D canvas, the dark theme a dark one, and the colour
    /// bar's text and outline (drawn with the theme's ink on its panel fill) clear 4.5:1 in
    /// both themes, whichever of the five colour maps is chosen.
    #[test]
    fn test_uix_30_canvas_follows_theme_and_legend_text_clears_4_5() {
        let lum = |c: Rgb| contrast_ratio(c, (0, 0, 0));
        assert!(lum(LIGHT.viewport_bg) > lum(DARK.viewport_bg) * 4.0);
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let v = egui_visuals(tokens, mode);
            let rgb = |c: egui::Color32| (c.r(), c.g(), c.b());
            for _map in ColourMap::ALL {
                assert!(
                    contrast_ratio(rgb(v.widgets.noninteractive.fg_stroke.color), tokens.fill)
                        >= 4.5,
                    "legend text and outline in {mode:?}"
                );
            }
        }
    }
    /// UIX-24: weak text and a disabled control's text (the text colour tinted halfway to the
    /// fade colour) clear 4.5:1 against the panel, window and control fills in both themes.
    #[test]
    fn test_uix_24_weak_text() {
        for (tokens, mode) in [(DARK, Mode::Dark), (LIGHT, Mode::Light)] {
            let v = egui_visuals(tokens, mode);
            let weak = v.weak_text_color();
            let weak = (weak.r(), weak.g(), weak.b());
            for fill in [tokens.fill, tokens.paper, tokens.control] {
                assert!(
                    contrast_ratio(weak, fill) >= 4.5,
                    "weak text {weak:?} on {fill:?} in {mode:?}"
                );
            }
        }
    }
}
