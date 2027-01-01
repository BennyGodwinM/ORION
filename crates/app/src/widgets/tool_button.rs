//! UIX-29 / UIX-31 / UIX-32: the main window's tool buttons — each with one icon from the app's
//! own icon set (drawn here with egui shapes, one stroke width, no third-party artwork) and a
//! text label of 3 words or fewer. In compact mode a button shows its icon only, and its tooltip
//! names the command and its shortcut; its accessible name stays the label in both modes.

use crate::theme;

/// The one stroke width every icon is drawn with (UIX-31).
pub const ICON_STROKE: f32 = 1.5;
/// The icon's square side.
pub const ICON_SIZE: f32 = 16.0;
/// Tooltips show this soon after the pointer rests (UIX-32: under 500 ms).
pub const TOOLTIP_DELAY_SECONDS: f32 = 0.3;

/// The grid every icon is designed on: points are whole units of a `GRID` x `GRID` square
/// (style guide A.4), scaled to `ICON_SIZE` on screen with the one `ICON_STROKE`.
pub const GRID: u8 = 24;
/// The room between an icon and the label beside it inside one button.
const ICON_GAP: f32 = 4.0;

/// One piece of an icon, in grid units.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// A polyline through the points.
    Line(&'static [(u8, u8)]),
    /// A closed outline through the points.
    Closed(&'static [(u8, u8)]),
    /// A circle outline: centre and radius.
    Ring((u8, u8), u8),
    /// A filled dot (no stroke).
    Dot((u8, u8)),
}

/// The app's own icons: the one icon set (UIX-31). Every icon of the UI is one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Geometry,
    Mesh,
    CaseSetup,
    Run,
    Results,
    History,
    Layouts,
    About,
    New,
    Open,
    Save,
    Undo,
    Redo,
    Pause,
    Stop,
    Delete,
    Search,
    Settings,
    Help,
    Close,
    SortAscending,
    SortDescending,
}

/// UIX-31: the 12 common actions of the requirement and the standard symbol of each, as the
/// style guide (`docs/design/brand.md`, "Icons") lists them.
pub const COMMON_ACTIONS: [(&str, Icon); 12] = [
    ("new", Icon::New),
    ("open", Icon::Open),
    ("save", Icon::Save),
    ("undo", Icon::Undo),
    ("redo", Icon::Redo),
    ("run", Icon::Run),
    ("pause", Icon::Pause),
    ("stop", Icon::Stop),
    ("delete", Icon::Delete),
    ("search", Icon::Search),
    ("settings", Icon::Settings),
    ("help", Icon::Help),
];

impl Icon {
    pub const ALL: [Icon; 22] = [
        Icon::Geometry,
        Icon::Mesh,
        Icon::CaseSetup,
        Icon::Run,
        Icon::Results,
        Icon::History,
        Icon::Layouts,
        Icon::About,
        Icon::New,
        Icon::Open,
        Icon::Save,
        Icon::Undo,
        Icon::Redo,
        Icon::Pause,
        Icon::Stop,
        Icon::Delete,
        Icon::Search,
        Icon::Settings,
        Icon::Help,
        Icon::Close,
        Icon::SortAscending,
        Icon::SortDescending,
    ];

    /// What the icon is drawn from.
    pub fn parts(self) -> &'static [Part] {
        use Part::{Closed, Dot, Line, Ring};
        match self {
            // A cube: front square and the receding top and right edges.
            Icon::Geometry => &[
                Closed(&[(3, 8), (16, 8), (16, 21), (3, 21)]),
                Line(&[(3, 8), (8, 3), (21, 3), (21, 16), (16, 21)]),
                Line(&[(16, 8), (21, 3)]),
            ],
            // A 3 by 3 grid.
            Icon::Mesh => &[
                Closed(&[(3, 3), (21, 3), (21, 21), (3, 21)]),
                Line(&[(9, 3), (9, 21)]),
                Line(&[(15, 3), (15, 21)]),
                Line(&[(3, 9), (21, 9)]),
                Line(&[(3, 15), (21, 15)]),
            ],
            // Three sliders.
            Icon::CaseSetup => &[
                Line(&[(3, 7), (21, 7)]),
                Line(&[(3, 12), (21, 12)]),
                Line(&[(3, 17), (21, 17)]),
                Ring((8, 7), 2),
                Ring((16, 12), 2),
                Ring((11, 17), 2),
            ],
            // A play triangle.
            Icon::Run => &[Closed(&[(6, 3), (20, 12), (6, 21)])],
            // A bar chart on an axis.
            Icon::Results => &[
                Line(&[(3, 21), (21, 21)]),
                Line(&[(7, 21), (7, 13)]),
                Line(&[(12, 21), (12, 6)]),
                Line(&[(17, 21), (17, 10)]),
            ],
            // A clock.
            Icon::History => &[Ring((12, 12), 9), Line(&[(12, 7), (12, 12), (16, 14)])],
            // Three panels: one left column, two stacked on the right.
            Icon::Layouts => &[
                Closed(&[(3, 3), (21, 3), (21, 21), (3, 21)]),
                Line(&[(10, 3), (10, 21)]),
                Line(&[(10, 13), (21, 13)]),
            ],
            // An "i" in a circle.
            Icon::About => &[Ring((12, 12), 9), Line(&[(12, 11), (12, 17)]), Dot((12, 7))],
            // A page with a folded corner and a plus.
            Icon::New => &[
                Closed(&[(5, 3), (14, 3), (19, 8), (19, 21), (5, 21)]),
                Line(&[(12, 10), (12, 18)]),
                Line(&[(8, 14), (16, 14)]),
            ],
            // A folder.
            Icon::Open => &[Closed(&[
                (3, 5),
                (9, 5),
                (12, 8),
                (21, 8),
                (21, 19),
                (3, 19),
            ])],
            // A floppy disk.
            Icon::Save => &[
                Closed(&[(4, 3), (17, 3), (21, 7), (21, 21), (4, 21)]),
                Line(&[(8, 3), (8, 8), (15, 8), (15, 3)]),
                Line(&[(8, 21), (8, 14), (17, 14), (17, 21)]),
            ],
            // An arrow turning back to the left.
            Icon::Undo => &[
                Line(&[(8, 4), (3, 9), (8, 14)]),
                Line(&[
                    (3, 9),
                    (15, 9),
                    (19, 11),
                    (20, 14),
                    (19, 18),
                    (15, 20),
                    (9, 20),
                ]),
            ],
            // Its mirror image.
            Icon::Redo => &[
                Line(&[(16, 4), (21, 9), (16, 14)]),
                Line(&[
                    (21, 9),
                    (9, 9),
                    (5, 11),
                    (4, 14),
                    (5, 18),
                    (9, 20),
                    (15, 20),
                ]),
            ],
            // Two bars.
            Icon::Pause => &[
                Closed(&[(6, 4), (10, 4), (10, 20), (6, 20)]),
                Closed(&[(14, 4), (18, 4), (18, 20), (14, 20)]),
            ],
            // A square.
            Icon::Stop => &[Closed(&[(5, 5), (19, 5), (19, 19), (5, 19)])],
            // A bin with its lid.
            Icon::Delete => &[
                Line(&[(3, 6), (21, 6)]),
                Line(&[(9, 6), (9, 3), (15, 3), (15, 6)]),
                Line(&[(5, 6), (6, 21), (18, 21), (19, 6)]),
                Line(&[(10, 10), (10, 17)]),
                Line(&[(14, 10), (14, 17)]),
            ],
            // A magnifying glass.
            Icon::Search => &[Ring((10, 10), 7), Line(&[(15, 15), (21, 21)])],
            // A gear.
            Icon::Settings => &[
                Closed(&[
                    (10, 3),
                    (14, 3),
                    (15, 6),
                    (18, 5),
                    (21, 9),
                    (18, 11),
                    (18, 13),
                    (21, 15),
                    (18, 19),
                    (15, 18),
                    (14, 21),
                    (10, 21),
                    (9, 18),
                    (6, 19),
                    (3, 15),
                    (6, 13),
                    (6, 11),
                    (3, 9),
                    (6, 5),
                    (9, 6),
                ]),
                Ring((12, 12), 3),
            ],
            // A question mark in a circle.
            Icon::Help => &[
                Ring((12, 12), 10),
                Line(&[
                    (9, 9),
                    (10, 7),
                    (12, 6),
                    (14, 7),
                    (15, 9),
                    (12, 12),
                    (12, 14),
                ]),
                Dot((12, 18)),
            ],
            // A diagonal cross.
            Icon::Close => &[Line(&[(6, 6), (18, 18)]), Line(&[(18, 6), (6, 18)])],
            // A chevron pointing up, or down.
            Icon::SortAscending => &[Line(&[(6, 15), (12, 9), (18, 15)])],
            Icon::SortDescending => &[Line(&[(6, 9), (12, 15), (18, 9)])],
        }
    }

    /// Paints the icon into `rect` with `color`, every line at `ICON_STROKE`.
    pub(crate) fn paint(self, painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
        let s = egui::Stroke::new(ICON_STROKE, color);
        let unit = rect.width() / f32::from(GRID);
        let p = |(x, y): (u8, u8)| rect.min + egui::vec2(f32::from(x), f32::from(y)) * unit;
        let points = |list: &[(u8, u8)]| list.iter().map(|q| p(*q)).collect::<Vec<_>>();
        for part in self.parts() {
            match part {
                Part::Line(list) => {
                    painter.add(egui::Shape::line(points(list), s));
                }
                Part::Closed(list) => {
                    painter.add(egui::Shape::closed_line(points(list), s));
                }
                Part::Ring(centre, radius) => {
                    painter.circle_stroke(p(*centre), f32::from(*radius) * unit, s);
                }
                Part::Dot(centre) => {
                    painter.circle_filled(p(*centre), ICON_STROKE * 0.8, color);
                }
            }
        }
    }
}

/// The icon of the common action `label` begins with, for the places whose label is data (the
/// Project menu and error banners). "Open …" means opening a file or project; opening the
/// Settings pages is the settings action.
pub fn action_icon(label: &str) -> Option<Icon> {
    // The action is read from the English words, so another language keeps its icons.
    let label = ui_text::english_of(label);
    let first = label.split_whitespace().next()?.trim_end_matches('…');
    if label.contains("Settings") {
        return Some(Icon::Settings);
    }
    let first = first.to_ascii_lowercase();
    COMMON_ACTIONS
        .iter()
        .find(|(action, _)| *action == first)
        .map(|(_, icon)| *icon)
}

/// The tooltip a compact button shows: the command and, if it has one, its shortcut.
pub fn tooltip(label: &str, shortcut: Option<&str>) -> String {
    match shortcut {
        Some(shortcut) => format!("{label} ({shortcut})"),
        None => label.to_string(),
    }
}

/// A selectable tool button: the icon, then the label unless `compact`. Its hover tooltip names
/// the command and its shortcut (BAS-13, UIX-06, UIX-32), in both modes.
/// The accessible name is `label` either way.
pub fn tool_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    compact: bool,
    shortcut: Option<&str>,
) -> egui::Response {
    if !compact {
        return ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let color = ui.visuals().widgets.inactive.fg_stroke.color;
                let drawn = paint_icon(ui, icon, color);
                record_drawn(icon, label, true, drawn.rect);
                crate::widgets::selectable::selectable_label(ui, selected, label)
            })
            .inner
            .on_hover_text(tooltip(label, shortcut));
    }
    // Room for the icon inside the button: spaces in its own text, so it keeps the shared
    // selectable look, focus ring and keyboard behaviour.
    let response = crate::widgets::selectable::selectable_label(ui, selected, "     ");
    let color = if selected {
        theme::color32(theme::tokens_for(ui.visuals()).on_accent)
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let icon_rect =
        egui::Rect::from_center_size(response.rect.center(), egui::vec2(ICON_SIZE, ICON_SIZE));
    icon.paint(ui.painter(), icon_rect, color);
    record_drawn(icon, label, false, icon_rect);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    response.on_hover_text(tooltip(label, shortcut))
}

/// A disabled tool: its icon (dimmed) and its label, drawn as `add_disabled` does so it takes no
/// keyboard focus. In compact mode the icon alone, with the label as its hover text.
pub fn disabled_tool(ui: &mut egui::Ui, icon: Icon, label: &str, compact: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let response = paint_icon(
            ui,
            icon,
            ui.visuals().widgets.noninteractive.fg_stroke.color,
        );
        record_drawn(icon, label, !compact, response.rect);
        if compact {
            response.on_hover_text(ui_text::tr!(
                "widgets.tool_button.not_available_yet",
                label = label
            ));
        } else {
            let hover = ui_text::tr!("widgets.tool_button.not_available_yet", label = label);
            crate::widgets::skippable::add_disabled_label(ui, label, &hover);
        }
    });
}

/// UIX-01: one icon drawn in a frame, with its label, whether the label was shown beside it,
/// and where it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnIcon {
    pub icon: Icon,
    pub label: String,
    pub label_shown: bool,
    pub rect: egui::Rect,
}

type DrawnList = std::cell::RefCell<Vec<DrawnIcon>>;

thread_local! {
    /// The toolbar icons (workflow steps and tool buttons) drawn since the last
    /// [`take_drawn`], for the UIX-01 audit. Every icon of the app is drawn by this module
    /// (a source scan checks this), so this list and [`DRAWN_ACTIONS`] hold every icon on screen.
    static DRAWN: DrawnList = const { std::cell::RefCell::new(Vec::new()) };
    /// The icons of ordinary buttons (UIX-31), drawn since the last [`take_drawn_actions`].
    static DRAWN_ACTIONS: DrawnList = const { std::cell::RefCell::new(Vec::new()) };
}

fn record(list: &'static std::thread::LocalKey<DrawnList>, drawn: DrawnIcon) {
    list.with(|d| {
        let mut d = d.borrow_mut();
        // Bounded: only the audits drain it, so a long session keeps the last few hundred.
        if d.len() >= 512 {
            d.clear();
        }
        d.push(drawn);
    });
}

pub(crate) fn record_drawn(icon: Icon, label: &str, label_shown: bool, rect: egui::Rect) {
    let label = label.to_string();
    record(
        &DRAWN,
        DrawnIcon {
            icon,
            label,
            label_shown,
            rect,
        },
    );
}

fn record_action(icon: Icon, label: &str, label_shown: bool, rect: egui::Rect) {
    let label = label.to_string();
    record(
        &DRAWN_ACTIONS,
        DrawnIcon {
            icon,
            label,
            label_shown,
            rect,
        },
    );
}

/// The toolbar icons drawn on this thread since the last call, oldest first.
pub fn take_drawn() -> Vec<DrawnIcon> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// The button icons drawn on this thread since the last call, oldest first.
pub fn take_drawn_actions() -> Vec<DrawnIcon> {
    DRAWN_ACTIONS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// The label of a button that carries `icon` before its words: the words are the button's whole
/// text (and accessible name), with room for the icon before them.
fn icon_text(ui: &egui::Ui, label: &str, color: Option<egui::Color32>) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        label,
        ICON_SIZE + ICON_GAP,
        egui::TextFormat {
            font_id: egui::TextStyle::Button.resolve(ui.style()),
            color: color.unwrap_or(egui::Color32::PLACEHOLDER),
            valign: ui.layout().vertical_align(),
            ..Default::default()
        },
    );
    job
}

/// UIX-31: the button `add` builds from the text it is given, with `icon` drawn before the
/// label. `color` is for a filled button whose text has its own theme colour.
pub fn with_icon(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    color: Option<egui::Color32>,
    add: impl FnOnce(&mut egui::Ui, egui::WidgetText) -> egui::Response,
) -> egui::Response {
    let job = icon_text(ui, label, color);
    let size = ui.fonts(|f| f.layout_job(job.clone())).size();
    let response = add(ui, job.into());
    if ui.is_rect_visible(response.rect) {
        let inner = response.rect.shrink2(ui.spacing().button_padding);
        let at = ui.layout().align_size_within_rect(size, inner);
        let rect = egui::Rect::from_min_size(
            egui::pos2(at.left(), response.rect.center().y - ICON_SIZE / 2.0),
            egui::Vec2::splat(ICON_SIZE),
        );
        let color = color.unwrap_or_else(|| ui.style().interact(&response).fg_stroke.color);
        icon.paint(ui.painter(), rect, color);
        record_action(icon, label, true, rect);
    }
    response
}

/// An ordinary button with `icon` before its label (UIX-31).
pub fn action_button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    with_icon(ui, icon, label, None, |ui, text| ui.button(text))
}

/// A button that shows `icon` alone; `name` is its accessible name (the caller adds the hover
/// text).
pub fn icon_only_button(ui: &mut egui::Ui, icon: Icon, name: &str) -> egui::Response {
    // As wide as a one-character text button, so a row lays out the same with either.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let character = ui.fonts(|f| f.glyph_width(&font, '?'));
    let size = egui::vec2(
        character + 2.0 * ui.spacing().button_padding.x,
        ui.spacing().interact_size.y,
    );
    // A space, not no text: egui cannot lay out an empty text at the end of a wrapped row.
    let button = egui::Button::new(" ")
        .wrap_mode(egui::TextWrapMode::Extend)
        .min_size(size);
    let response = ui.add(button);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if ui.is_rect_visible(response.rect) {
        let rect =
            egui::Rect::from_center_size(response.rect.center(), egui::Vec2::splat(ICON_SIZE));
        let color = ui.style().interact(&response).fg_stroke.color;
        icon.paint(ui.painter(), rect, color);
        record_action(icon, name, false, rect);
    }
    response
}

/// An icon beside a field's caption (the search boxes).
pub fn icon_mark(ui: &mut egui::Ui, icon: Icon, label: &str) {
    let color = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let response = paint_icon(ui, icon, color);
    record_action(icon, label, true, response.rect);
}

/// Draws `icon` over part of a widget another library painted (a dock tab's close button).
pub fn overlay_icon(
    painter: &egui::Painter,
    icon: Icon,
    rect: egui::Rect,
    color: egui::Color32,
    name: &str,
) {
    icon.paint(painter, rect, color);
    record_action(icon, name, false, rect);
}

/// Paints `icon` into `rect` (the workflow steps in `shell` draw their own pills round it).
pub(crate) fn paint_icon_at(
    painter: &egui::Painter,
    icon: Icon,
    rect: egui::Rect,
    color: egui::Color32,
) {
    icon.paint(painter, rect, color);
}

fn paint_icon(ui: &mut egui::Ui, icon: Icon, color: egui::Color32) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ICON_SIZE, ICON_SIZE), egui::Sense::hover());
    icon.paint(ui.painter(), rect, color);
    response
}

/// Every label passed to the main window's tool buttons has at most 3 words (UIX-32).
pub fn label_word_count(label: &str) -> usize {
    label.split_whitespace().filter(|w| *w != "&").count()
}
