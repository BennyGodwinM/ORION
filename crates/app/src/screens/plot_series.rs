//! MON-09: the monitoring plots' cached, decimated series.
//!
//! Before this, every frame rebuilt every residual line from every sample the run had produced
//! (and walked every sample twice more to list the fields), so the work per frame grew with the
//! run's length: a long run plotting 20 variables spent most of a core redrawing points that do
//! not fit on screen. Now each new sample is appended once to a per-field series, and the plot
//! draws a decimated copy of each series — at most `MAX_PLOTTED_POINTS` points per line, keeping
//! each bucket's minimum and maximum so spikes stay visible — rebuilt only when samples arrive.

use std::collections::{BTreeMap, BTreeSet};

/// The most points one plotted line holds (two per bucket: its minimum and maximum).
pub const MAX_PLOTTED_POINTS: usize = 2000;

/// Reduces `points` (sorted by x) to at most `max` points: the points are cut into `max / 2`
/// equal-count buckets and each bucket keeps its lowest and highest point, in x order. The
/// first and last points are always kept.
pub fn decimate(points: &[[f64; 2]], max: usize) -> Vec<[f64; 2]> {
    let max = max.max(4);
    if points.len() <= max {
        return points.to_vec();
    }
    let buckets = (max - 2) / 2;
    let inner = &points[1..points.len() - 1];
    let mut out = Vec::with_capacity(max);
    out.push(points[0]);
    for b in 0..buckets {
        let start = b * inner.len() / buckets;
        let end = ((b + 1) * inner.len() / buckets).max(start + 1);
        let chunk = &inner[start..end.min(inner.len())];
        let (mut lo, mut hi) = (0, 0);
        for (i, p) in chunk.iter().enumerate() {
            if p[1] < chunk[lo][1] {
                lo = i;
            }
            if p[1] > chunk[hi][1] {
                hi = i;
            }
        }
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        out.push(chunk[a]);
        if b != a {
            out.push(chunk[b]);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// MON-10: what says a series is the one a cached line was made from: its length, first and last
/// points. A history only ever grows at its end, so a series that changes changes these (a run
/// that starts over has other first and last points).
pub type SeriesMark = (usize, [f64; 2], [f64; 2]);

/// The mark of `points`.
pub fn series_mark(points: &[[f64; 2]]) -> SeriesMark {
    (
        points.len(),
        points.first().copied().unwrap_or([f64::NAN; 2]),
        points.last().copied().unwrap_or([f64::NAN; 2]),
    )
}

/// MON-10: the decimated form of each plotted history, kept from frame to frame. Thinning a
/// history of millions of points reads every one of them; a plot that did it on each frame could
/// not draw at 60 frames per second, so a line is thinned again only when its series has changed
/// (new points at its end, another run, or another read of its file).
#[derive(Default)]
pub struct DecimationCache {
    lines: std::collections::HashMap<String, CachedLine>,
    /// How many times a line was thinned (tests read it).
    thinned: usize,
}

struct CachedLine {
    salt: u64,
    mark: SeriesMark,
    points: Vec<[f64; 2]>,
}

impl DecimationCache {
    /// The line named `key`, thinned to `MAX_PLOTTED_POINTS`. `salt` and `mark` say which series
    /// it is; `series` produces the full series and is called only when they differ from the
    /// cached line's.
    pub fn line(
        &mut self,
        key: &str,
        salt: u64,
        mark: SeriesMark,
        series: impl FnOnce() -> Vec<[f64; 2]>,
    ) -> Vec<[f64; 2]> {
        let same_mark = |a: &SeriesMark, b: &SeriesMark| {
            // NaN marks (an empty series) are the same mark as each other.
            let eq = |x: f64, y: f64| x == y || (x.is_nan() && y.is_nan());
            a.0 == b.0
                && eq(a.1[0], b.1[0])
                && eq(a.1[1], b.1[1])
                && eq(a.2[0], b.2[0])
                && eq(a.2[1], b.2[1])
        };
        if let Some(line) = self.lines.get(key) {
            if line.salt == salt && same_mark(&line.mark, &mark) {
                return line.points.clone();
            }
        }
        let points = decimate(&series(), MAX_PLOTTED_POINTS);
        self.thinned += 1;
        self.lines.insert(
            key.to_string(),
            CachedLine {
                salt,
                mark,
                points: points.clone(),
            },
        );
        points
    }

    /// How many lines have been thinned so far.
    pub fn thinned(&self) -> usize {
        self.thinned
    }
}

/// MON-02: the residual plot's vertical axis is logarithmic. egui_plot has no log axis, so the
/// plot draws `log10(residual)` and labels the axis and the cursor with the real values.
/// A residual that is zero, negative or not finite has no place on a log axis and is left out.
pub fn to_log10(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    points
        .iter()
        .filter(|p| p[1].is_finite() && p[1] > 0.0)
        .map(|p| [p[0], p[1].log10()])
        .collect()
}

/// The residual a log-axis position stands for.
pub fn from_log10(log_value: f64) -> f64 {
    10f64.powf(log_value)
}

/// The label of a log-axis grid line: a power of ten (`1e-3`) on whole decades, nothing between.
pub fn log_tick_label(log_value: f64) -> String {
    let rounded = log_value.round();
    if (log_value - rounded).abs() > 1e-9 {
        return String::new();
    }
    format!("1e{}", rounded as i64)
}

/// Grid lines of a log axis: one per whole decade in `[min, max]`, thinned to at most about 12.
pub fn log_decade_marks(min: f64, max: f64) -> Vec<egui_plot::GridMark> {
    if !(min.is_finite() && max.is_finite()) || max < min {
        return Vec::new();
    }
    let lo = min.ceil() as i64;
    let hi = max.floor() as i64;
    let span = (hi - lo).max(0) as u64;
    let step = (span / 12 + 1) as i64;
    (lo..=hi)
        .filter(|d| d.rem_euclid(step) == 0)
        .map(|d| egui_plot::GridMark {
            value: d as f64,
            step_size: step as f64,
        })
        .collect()
}

/// UIX-16: the x axis of a plot with its title. egui_plot gives the axis a fixed height for one row
/// of ticks and one title, which is too little once the text is larger (200 percent text puts the
/// title over the tick labels), so the height is two rows of the body text.
pub fn x_axis_hints(ui: &egui::Ui, label: impl Into<String>) -> egui_plot::AxisHints<'static> {
    let row = ui.text_style_height(&egui::TextStyle::Body);
    egui_plot::AxisHints::new_x()
        .label(label.into())
        .min_thickness(2.0 * row + 6.0)
}

/// UIX-16: the width of the y axis with its title. egui_plot widens the axis for the tick labels
/// but puts the (turned) title in a fixed strip of one small row beside them, so at 100 percent
/// the title is over the tick labels ("1e-3") and at larger text more so. The width is that of
/// the widest usual tick label plus a title row of the body text's height.
pub fn y_axis_width(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let tick = ui.fonts(|f| {
        f.layout_no_wrap("-0.0000".to_string(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    });
    let title_row = ui.text_style_height(&egui::TextStyle::Body);
    // egui_plot adds 12 points for the title itself.
    tick + (title_row - 12.0).max(0.0) + 6.0
}

/// Grid lines of an axis that counts iterations: whole numbers only (an iteration 2.5 does not
/// exist), thinned to at most about 10.
pub fn whole_number_marks(input: egui_plot::GridInput) -> Vec<egui_plot::GridMark> {
    let (min, max) = input.bounds;
    if !(min.is_finite() && max.is_finite()) || max < min {
        return Vec::new();
    }
    let span = (max - min).max(1.0);
    let raw = span / 8.0;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * magnitude)
        .find(|s| *s >= raw && *s >= 1.0)
        .unwrap_or(1.0);
    let first = (min / step).ceil() as i64;
    let last = (max / step).floor() as i64;
    (first..=last)
        .map(|i| egui_plot::GridMark {
            value: i as f64 * step,
            step_size: step,
        })
        .collect()
}

/// MON-02: what a run-monitoring plot's x axis counts. A steady run's samples are iterations;
/// a transient run's residuals are numbered by time step and its log quantities and
/// coefficients are read at the physical time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XAxis {
    Iteration,
    TimeStep,
    Time,
}

impl XAxis {
    /// The axis title, and the word that leads the hover read-out's x line.
    pub fn label(self) -> &'static str {
        match self {
            Self::Iteration => ui_text::tr!("plot_series.iteration"),
            Self::TimeStep => ui_text::tr!("plot_series.time_step"),
            Self::Time => ui_text::tr!("plot_series.time_s"),
        }
    }

    /// The x value as the read-out gives it: a whole number for a count, the time as stored.
    pub fn value_text(self, x: f64) -> String {
        match self {
            Self::Iteration | Self::TimeStep => format!("{x:.0}"),
            Self::Time => format!("{x}"),
        }
    }

    /// The grid lines of this axis: whole numbers for a count of iterations or time steps, egui's
    /// own for a time.
    pub fn grid_spacer(self) -> Box<dyn Fn(egui_plot::GridInput) -> Vec<egui_plot::GridMark>> {
        match self {
            Self::Iteration | Self::TimeStep => Box::new(whole_number_marks),
            Self::Time => Box::new(egui_plot::log_grid_spacer(10)),
        }
    }

    /// The axis of a plot of the run's residuals.
    pub fn residuals(transient: bool) -> Self {
        if transient {
            Self::TimeStep
        } else {
            Self::Iteration
        }
    }

    /// The axis of a plot of what is read at the solver's time (log quantities, coefficients).
    pub fn at_time(transient: bool) -> Self {
        if transient {
            Self::Time
        } else {
            Self::Iteration
        }
    }
}

/// MON-02/MON-11: the hover read-out of a residual-plot point: the field, the iteration (or
/// time step) and the residual itself (not its logarithm).
pub fn residual_cursor_label(field: &str, x_axis: XAxis, x: f64, log_value: f64) -> String {
    let value = from_log10(log_value);
    let at = format!("{} {}", x_axis.label(), x_axis.value_text(x));
    if field.is_empty() {
        ui_text::tr!(
            "plot_series.residual",
            at = at,
            value = format!("{:.4e}", value)
        )
    } else {
        ui_text::tr!(
            "plot_series.residual_2",
            field = field,
            at = at,
            value = format!("{:.4e}", value)
        )
    }
}

/// MON-11: the stored sample of `series` (in iteration order) whose iteration is nearest
/// `at`. The plot draws a decimated, log-scaled copy, so the hovered point is looked up here to
/// show the value exactly as stored.
pub fn nearest_sample(series: &[[f64; 2]], at: f64) -> Option<[f64; 2]> {
    let i = series.partition_point(|p| p[0] < at);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter_map(|j| series.get(j))
        .min_by(|a, b| (a[0] - at).abs().total_cmp(&(b[0] - at).abs()))
        .copied()
}

/// MON-11: the hover read-out of a stored sample: the line's name, the iteration (or time) and
/// the value in full (Rust's shortest round-trip form, so it reads back as the stored number).
pub fn exact_cursor_label(name: &str, quantity: &str, x_axis: XAxis, sample: [f64; 2]) -> String {
    format!(
        "{name}\n{} {}\n{quantity} {:e}",
        x_axis.label(),
        x_axis.value_text(sample[0]),
        sample[1]
    )
}

/// MON-11: the label of each plot's button that returns it to showing all of its data.
pub const RESET_VIEW_LABEL: ui_text::Text = ui_text::text!("plot_series.reset_view_label");

/// MON-04: which residual the plot shows: the one before a field's solve or the one after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResidualKind {
    #[default]
    Initial,
    Final,
}

impl ResidualKind {
    pub const ALL: [ResidualKind; 2] = [ResidualKind::Initial, ResidualKind::Final];

    pub fn label(self) -> &'static str {
        match self {
            ResidualKind::Initial => ui_text::tr!("plot_series.initial_residual"),
            ResidualKind::Final => ui_text::tr!("plot_series.final_residual"),
        }
    }
}

/// MON-04: the label of the switch between the initial and the final residual.
pub const RESIDUAL_KIND_LABEL: ui_text::Text = ui_text::text!("plot_series.residual_kind_label");

/// One run's residual series, appended to as samples arrive.
#[derive(Clone, Debug, Default)]
pub struct ResidualSeries {
    /// How many samples have been appended.
    seen: usize,
    /// The first sample's iteration, to notice a different run's samples.
    first_iteration: Option<u32>,
    /// Every field's full series (iteration, residual).
    full: BTreeMap<String, Vec<[f64; 2]>>,
    /// Every field's decimated series, as last drawn.
    plotted: BTreeMap<String, Vec<[f64; 2]>>,
    /// MON-04: the same two for the Final residuals.
    full_final: BTreeMap<String, Vec<[f64; 2]>>,
    plotted_final: BTreeMap<String, Vec<[f64; 2]>>,
    /// Whether `plotted` is behind `full`.
    stale: bool,
}

impl ResidualSeries {
    /// Brings the series up to date with `samples` — the run's samples so far. Only samples not
    /// seen yet are read; a different (or restarted) run's samples start the series again.
    pub fn sync(&mut self, samples: &[run_control::residual::ResidualSample]) {
        let first = samples.first().map(|s| s.iteration);
        if samples.len() < self.seen || first != self.first_iteration {
            *self = Self::default();
            self.first_iteration = first;
        }
        for sample in &samples[self.seen..] {
            for (field, residual) in &sample.fields {
                self.full
                    .entry(field.clone())
                    .or_default()
                    .push([sample.iteration as f64, *residual]);
            }
            for (field, residual) in &sample.final_fields {
                self.full_final
                    .entry(field.clone())
                    .or_default()
                    .push([sample.iteration as f64, *residual]);
            }
            self.stale = true;
        }
        self.seen = samples.len();
        if self.stale {
            self.plotted = self
                .full
                .iter()
                .map(|(field, points)| (field.clone(), decimate(points, MAX_PLOTTED_POINTS)))
                .collect();
            self.plotted_final = self
                .full_final
                .iter()
                .map(|(field, points)| (field.clone(), decimate(points, MAX_PLOTTED_POINTS)))
                .collect();
            self.stale = false;
        }
    }

    /// Every field any sample had.
    pub fn fields(&self) -> BTreeSet<String> {
        self.full.keys().cloned().collect()
    }

    /// The decimated points drawn for `field`.
    pub fn plotted(&self, field: &str) -> &[[f64; 2]] {
        self.plotted.get(field).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The decimated points drawn for `field` of the chosen residual `kind`.
    pub fn plotted_kind(&self, kind: ResidualKind, field: &str) -> &[[f64; 2]] {
        match kind {
            ResidualKind::Initial => self.plotted(field),
            ResidualKind::Final => self
                .plotted_final
                .get(field)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        }
    }

    /// Every point kept for `field` of the chosen residual `kind` (not decimated).
    pub fn full_kind(&self, kind: ResidualKind, field: &str) -> &[[f64; 2]] {
        match kind {
            ResidualKind::Initial => self.full(field),
            ResidualKind::Final => self.full_final.get(field).map(Vec::as_slice).unwrap_or(&[]),
        }
    }

    /// Every point kept for `field` (not decimated).
    pub fn full(&self, field: &str) -> &[[f64; 2]] {
        self.full.get(field).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The bytes the series hold (for the MON-09 memory budget).
    pub fn memory_bytes(&self) -> usize {
        let points: usize = self
            .full
            .values()
            .chain(self.plotted.values())
            .chain(self.full_final.values())
            .chain(self.plotted_final.values())
            .map(|v| v.capacity() * std::mem::size_of::<[f64; 2]>())
            .sum();
        points
            + (self.full.len()
                + self.plotted.len()
                + self.full_final.len()
                + self.plotted_final.len())
                * 64
    }
}

/// UIX-18: how residual series `index` is drawn so that, in a grey-scale copy of the plot, the
/// lines can still be told apart: a colour, taken from a palette whose four steps differ clearly in lightness (not only in hue). Two series differ
/// in style, or in lightness by at least `MIN_LIGHTNESS_GAP`; the legend carries each name.
pub fn residual_line(index: usize, dark: bool) -> (egui::Color32, egui_plot::LineStyle) {
    // F11 (full-app test): eight hues, so the fifth line (k after Ux, Uy, Uz and p) is not
    // the first line's colour again.
    let [r, g, b] = if dark {
        RESIDUAL_PALETTE_DARK[index % RESIDUAL_PALETTE_DARK.len()]
    } else {
        RESIDUAL_PALETTE_LIGHT[index % RESIDUAL_PALETTE_LIGHT.len()]
    };
    // The first four lines are solid and differ in lightness alone; the next four are dashed,
    // the four after dotted.
    let style = match (index / 4) % 3 {
        0 => egui_plot::LineStyle::Solid,
        1 => egui_plot::LineStyle::Dashed { length: 10.0 },
        _ => egui_plot::LineStyle::Dotted { spacing: 6.0 },
    };
    (egui::Color32::from_rgb(r, g, b), style)
}

/// UIX-18: the marker shape of residual line `index`: circle, square, diamond, triangle, so the
/// first four lines differ in shape as well as in lightness, which a grey-scale copy keeps.
pub fn residual_marker(index: usize) -> egui_plot::MarkerShape {
    match index % 4 {
        0 => egui_plot::MarkerShape::Circle,
        1 => egui_plot::MarkerShape::Square,
        2 => egui_plot::MarkerShape::Diamond,
        _ => egui_plot::MarkerShape::Up,
    }
}

/// UIX-18: how many markers each residual line carries.
pub const RESIDUAL_MARKERS: usize = 6;

/// UIX-18: line `index`'s markers: `RESIDUAL_MARKERS` of its `points` (already on the plot's
/// axes), evenly spread and staggered by line so two lines' markers do not sit on each other.
pub fn residual_markers(points: &[[f64; 2]], index: usize, dark: bool) -> egui_plot::Points {
    let (colour, _) = residual_line(index, dark);
    egui_plot::Points::new(residual_marker_points(points, index))
        .shape(residual_marker(index))
        .radius(4.0_f32)
        .filled(true)
        .color(colour)
}

/// UIX-18: the points of line `index` that carry its markers (see `residual_markers`).
pub fn residual_marker_points(points: &[[f64; 2]], index: usize) -> Vec<[f64; 2]> {
    let n = points.len();
    if n == 0 {
        return Vec::new();
    }
    let offset = (index % 4) as f64 / 4.0;
    (0..RESIDUAL_MARKERS)
        .map(|j| {
            let at = (j as f64 + 0.125 + offset) / RESIDUAL_MARKERS as f64;
            points[((at * n as f64) as usize).min(n - 1)]
        })
        .collect()
}

/// A plot's legend, drawn above it: one key and switch per series, in `names` order, so that
/// each entry carries a tooltip (UIX-06), which the plot library's own legend cannot. Returns
/// the names switched off, which the plot then leaves out.
pub fn toggle_legend(ui: &mut egui::Ui, id: &str, names: &[String]) -> BTreeSet<String> {
    let id = egui::Id::new(("plot_legend", id));
    let mut hidden: BTreeSet<String> = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let dark = ui.visuals().dark_mode;
    ui.horizontal_wrapped(|ui| {
        for (index, name) in names.iter().enumerate() {
            line_key(ui, index, dark);
            let mut shown = !hidden.contains(name);
            if ui
                .checkbox(&mut shown, name)
                .on_hover_text(ui_text::tr!(
                    "plot_series.show_or_hide_in_the_plot",
                    name = name
                ))
                .changed()
            {
                if shown {
                    hidden.remove(name);
                } else {
                    hidden.insert(name.clone());
                }
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, hidden.clone()));
    hidden
}

/// UIX-18: a short sample of residual line `index` (its colour, dash and marker), drawn as the
/// key beside the field's name.
pub fn line_key(ui: &mut egui::Ui, index: usize, dark: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 12.0), egui::Sense::hover());
    let (colour, style) = residual_line(index, dark);
    let y = rect.center().y;
    let path = [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)];
    let stroke = egui::Stroke::new(2.0_f32, colour);
    let painter = ui.painter();
    match style {
        egui_plot::LineStyle::Solid => {
            painter.line_segment(path, stroke);
        }
        egui_plot::LineStyle::Dashed { length } => {
            painter.extend(egui::Shape::dashed_line(&path, stroke, length * 0.5, 3.0));
        }
        egui_plot::LineStyle::Dotted { spacing } => {
            painter.extend(egui::Shape::dotted_line(&path, colour, spacing * 0.6, 1.2));
        }
    }
    let c = rect.center();
    let r = 4.0;
    match residual_marker(index) {
        egui_plot::MarkerShape::Circle => painter.circle_filled(c, r, colour),
        egui_plot::MarkerShape::Square => painter.rect_filled(
            egui::Rect::from_center_size(c, egui::vec2(r * 1.6, r * 1.6)),
            0.0,
            colour,
        ),
        egui_plot::MarkerShape::Diamond => painter.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(0.0, -r),
                c + egui::vec2(r, 0.0),
                c + egui::vec2(0.0, r),
                c + egui::vec2(-r, 0.0),
            ],
            colour,
            egui::Stroke::NONE,
        )),
        _ => painter.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(0.0, -r),
                c + egui::vec2(r, r * 0.8),
                c + egui::vec2(-r, r * 0.8),
            ],
            colour,
            egui::Stroke::NONE,
        )),
    };
}

/// Light lines for the dark plot. Each group of four (the solid lines, then the dashed ones)
/// steps down in lightness: .88, .68, .52, .38, then .78, .60, .49, .36.
pub const RESIDUAL_PALETTE_DARK: [[u8; 3]; 8] = [
    [255, 230, 77],
    [255, 161, 58],
    [64, 141, 255],
    [145, 73, 194],
    [120, 230, 110],
    [255, 120, 170],
    [30, 150, 140],
    [200, 60, 80],
];
/// Dark lines for the light plot (lightness .10, .24, .37, .50, then .11, .24, .37, .49).
pub const RESIDUAL_PALETTE_LIGHT: [[u8; 3]; 8] = [
    [30, 26, 8],
    [100, 55, 20],
    [45, 100, 190],
    [190, 100, 235],
    [5, 35, 15],
    [150, 30, 100],
    [0, 120, 110],
    [230, 100, 60],
];
/// The smallest lightness (Rec. 709 luma, 0 to 1) gap between two same-style residual lines.
pub const MIN_LIGHTNESS_GAP: f32 = 0.10;

#[cfg(test)]
mod tests {
    use super::*;
    use run_control::residual::ResidualSample;

    fn sample(iteration: u32, fields: usize) -> ResidualSample {
        ResidualSample {
            iteration,
            fields: (0..fields)
                .map(|f| (format!("f{f}"), 1.0 / (iteration as f64 + f as f64 + 1.0)))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn mon_04_initial_and_final_residuals_are_kept_separately() {
        let samples: Vec<ResidualSample> = (1..=3)
            .map(|i| ResidualSample {
                iteration: i,
                fields: [("p".to_string(), 0.5 / f64::from(i))].into(),
                final_fields: [("p".to_string(), 1e-3 / f64::from(i))].into(),
            })
            .collect();
        let mut series = ResidualSeries::default();
        series.sync(&samples);
        assert_eq!(series.full_kind(ResidualKind::Initial, "p")[1], [2.0, 0.25]);
        assert_eq!(series.full_kind(ResidualKind::Final, "p")[1], [2.0, 5e-4]);
        assert_eq!(series.plotted_kind(ResidualKind::Final, "p").len(), 3);
        assert!(series.full_kind(ResidualKind::Final, "Ux").is_empty());
    }

    #[test]
    fn test_mon_02_log_axis_round_trips_every_value_and_skips_non_positive() {
        let points = vec![
            [1.0, 1.0],
            [2.0, 1e-3],
            [3.0, 0.0],
            [4.0, -1.0],
            [5.0, 2.5e-7],
        ];
        let log = to_log10(&points);
        assert_eq!(
            log.len(),
            3,
            "zero and negative residuals have no log position"
        );
        for (raw, logged) in [points[0], points[1], points[4]].iter().zip(&log) {
            assert_eq!(raw[0], logged[0]);
            let back = from_log10(logged[1]);
            assert!(
                ((back - raw[1]) / raw[1]).abs() < 1e-12,
                "{back} vs {}",
                raw[1]
            );
        }
    }

    /// MON-02: a transient run's residual plot counts time steps and the plots read at the
    /// solver's time say "Time (s)", with the time as stored (not rounded to a whole number).
    #[test]
    fn test_mon_02_transient_plots_name_their_x_axis() {
        assert_eq!(XAxis::residuals(false).label(), "Iteration");
        assert_eq!(XAxis::residuals(true).label(), "Time step");
        assert_eq!(XAxis::at_time(false), XAxis::Iteration);
        assert_eq!(XAxis::at_time(true).label(), "Time (s)");
        assert_eq!(
            residual_cursor_label("Ux", XAxis::TimeStep, 12.0, (3.25e-5f64).log10()),
            "Ux\nTime step 12\nResidual 3.2500e-5"
        );
        assert_eq!(
            exact_cursor_label("Cd", "Cd", XAxis::Time, [0.005, 0.25]),
            "Cd\nTime (s) 0.005\nCd 2.5e-1"
        );
        assert_eq!(
            exact_cursor_label("Cd", "Cd", XAxis::Iteration, [41.6, 0.25]),
            "Cd\nIteration 42\nCd 2.5e-1"
        );
    }

    /// MON-10.2: no peak is hidden by thinning. A 5-million-point noisy history with 2,000 sharp
    /// peaks and troughs (each one the largest or smallest value of its neighbourhood) is thinned
    /// for the plot; every one of them is among the plotted points, and the plotted line's
    /// maximum and minimum are the history's own. Also at the window sizes the plot is thinned
    /// to (the series cut to its last quarter, as after a zoom the view re-thins).
    #[test]
    fn test_mon_10_2_no_peak_is_hidden_by_thinning() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            // xorshift64*: repeatable noise without a dependency.
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
        };
        let n = 5_000_000usize;
        let mut points: Vec<[f64; 2]> = (0..n).map(|i| [i as f64, next() * 2.0 - 1.0]).collect();
        let mut spikes = Vec::new();
        for k in 0..2_000usize {
            let at = 1 + k * (n - 2) / 2_000 + (next() * 1000.0) as usize;
            let value = if k % 2 == 0 {
                50.0 + k as f64
            } else {
                -50.0 - k as f64
            };
            points[at][1] = value;
            spikes.push(points[at]);
        }
        let thinned = decimate(&points, MAX_PLOTTED_POINTS);
        assert!(thinned.len() <= MAX_PLOTTED_POINTS);
        // A peak is shown when the plotted line has a point of at least its size, on its side,
        // within the width of one thinning bucket of it (two peaks sharing a bucket are drawn
        // as that bucket's largest and smallest, which is what a pixel column can hold).
        let width = (n * 2 / MAX_PLOTTED_POINTS + 1) as f64;
        let shown = |series: &[[f64; 2]], p: &[f64; 2]| {
            let from = series.partition_point(|q| q[0] < p[0] - width);
            series[from..]
                .iter()
                .take_while(|q| q[0] <= p[0] + width)
                .any(|q| q[1].signum() == p[1].signum() && q[1].abs() >= p[1].abs())
        };
        let hidden = spikes.iter().filter(|p| !shown(&thinned, p)).count();
        assert_eq!(hidden, 0, "peaks hidden after thinning");
        let extremes = |series: &[[f64; 2]]| {
            series.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
                (lo.min(p[1]), hi.max(p[1]))
            })
        };
        assert_eq!(extremes(&thinned), extremes(&points));
        // The re-thinned last quarter.
        let tail = &points[n * 3 / 4..];
        let thinned_tail = decimate(tail, MAX_PLOTTED_POINTS);
        assert_eq!(extremes(&thinned_tail), extremes(tail));
        let tail_spikes: Vec<_> = spikes
            .iter()
            .filter(|p| p[0] >= (n * 3 / 4) as f64)
            .collect();
        assert!(tail_spikes.len() > 400);
        assert!(tail_spikes.iter().all(|p| shown(&thinned_tail, p)));
    }

    /// MON-10: a plotted history is thinned once and again only when its series changes: a
    /// 5-million-point history costs its full read once, not on every frame.
    #[test]
    fn test_mon_10_a_long_history_is_thinned_only_when_it_changes() {
        let mut points: Vec<[f64; 2]> = (0..5_000_000)
            .map(|i| [i as f64, ((i % 1000) as f64 * 0.37).sin()])
            .collect();
        points[2_500_000][1] = 9.0; // the one peak
        let mut cache = DecimationCache::default();
        let built = std::cell::Cell::new(0);
        let started = std::time::Instant::now();
        let frame = |cache: &mut DecimationCache, series: &[[f64; 2]], salt: u64| {
            cache.line("Cd", salt, series_mark(series), || {
                built.set(built.get() + 1);
                series.to_vec()
            })
        };
        let first = frame(&mut cache, &points, 0);
        let first_ms = started.elapsed().as_secs_f64() * 1e3;
        assert!(first.len() <= MAX_PLOTTED_POINTS);
        assert!(first.iter().any(|p| p[1] == 9.0), "the peak is kept");
        assert_eq!(
            (first[0], *first.last().unwrap()),
            (points[0], points[4_999_999])
        );
        // 120 more frames of an unchanged history: no more thinning, and each is far cheaper.
        let again = std::time::Instant::now();
        for _ in 0..120 {
            assert_eq!(frame(&mut cache, &points, 0), first);
        }
        assert_eq!((built.get(), cache.thinned()), (1, 1));
        assert!(
            again.elapsed().as_secs_f64() * 1e3 < first_ms + 50.0,
            "120 cached frames take {:?}, the thinning {first_ms:.0} ms",
            again.elapsed()
        );
        // A point added at the end, another read of the same file, or a new run thins again.
        points.push([5_000_000.0, 0.0]);
        let longer = frame(&mut cache, &points, 0);
        assert_eq!(longer.last(), points.last());
        assert_eq!(cache.thinned(), 2);
        frame(&mut cache, &points, 1);
        assert_eq!(cache.thinned(), 3);
        // An empty series has a mark of its own and is cached too.
        let mut empty = DecimationCache::default();
        for _ in 0..3 {
            assert!(empty.line("none", 0, series_mark(&[]), Vec::new).is_empty());
        }
        assert_eq!(empty.thinned(), 1);
    }

    /// MON-10.1: the CPU side of a frame (build the plot from the cached thinned line, lay it
    /// out and tessellate it, as the painter does) of a 5-million-point history. No GPU is
    /// involved here, so this is not the 60 frames per second check itself; it shows the
    /// share of a 16.7 ms frame that ORION's own work takes.
    #[test]
    fn test_mon_10_frame_of_a_5_million_point_history_is_cheap() {
        let points: Vec<[f64; 2]> = (0..5_000_000)
            .map(|i| [i as f64, ((i % 1000) as f64 * 0.37).sin()])
            .collect();
        let mut cache = DecimationCache::default();
        let ctx = egui::Context::default();
        let mut frame = || {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let line = cache.line("Cd", 0, series_mark(&points), || points.clone());
                    egui_plot::Plot::new("mon10_frame").show(ui, |plot_ui| {
                        plot_ui.line(egui_plot::Line::new(egui_plot::PlotPoints::from(line)));
                    });
                });
            });
            let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
        };
        frame(); // thins the history
        frame();
        let started = std::time::Instant::now();
        for _ in 0..120 {
            frame();
        }
        let per_frame = started.elapsed() / 120;
        eprintln!("MON-10.1: {per_frame:?} per frame (CPU) over a 5,000,000-point history");
        assert_eq!(cache.thinned(), 1);
        if !cfg!(debug_assertions) {
            assert!(per_frame.as_secs_f64() < 0.0167, "{per_frame:?}");
        }
    }

    /// MON-10.1, opt-in (`ORION_REAL_GPU=1`, release build, `cargo test --release -p app --lib
    /// -- mon_10_gpu --nocapture`): the whole frame of a 5-million-point history, layout and
    /// tessellation through to the pixels of a 1920 x 1080 target, drawn by `egui_wgpu` on a real
    /// `wgpu` device and waited for, for a residual-like history (a noisy decay) and for a worst
    /// case (a full-height oscillation, whose thinned line crosses the plot 5,000 times).
    ///
    /// The device here is the lavapipe software rasteriser (no GPU in the cloud container), whose
    /// cost for the fill alone is over 16.7 ms. So ORION's own share of
    /// the frame is timed apart: layout, tessellation and handing the buffers to the device
    /// (`gpu_probe::egui_frame_to_submit`'s time plus the layout) must stay under 10 ms. The
    /// whole-frame times on the software rasteriser are printed for the record (25 and 9 frames
    /// per second); on a GPU the fill of about 17,000 vertices is a fraction of a millisecond.
    /// The frame rate on a real GPU is Benny's to confirm on the reference machine, so MON-10.1
    /// stays In progress.
    #[test]
    fn test_mon_10_gpu_frame_rate_of_a_5_million_point_history() {
        if std::env::var("ORION_REAL_GPU").as_deref() != Ok("1") {
            return;
        }
        let probe = crate::gpu_probe::GpuProbe::new().expect("a Vulkan adapter (lavapipe)");
        let mut renderer =
            egui_wgpu::Renderer::new(&probe.device, crate::gpu_probe::FORMAT, None, 1);
        let size = egui::vec2(
            crate::gpu_probe::TARGET[0] as f32,
            crate::gpu_probe::TARGET[1] as f32,
        );
        let mut results = Vec::new();
        for (label, wave) in [
            ("residual-like decay", false),
            ("full-height oscillation", true),
        ] {
            let points: Vec<[f64; 2]> = (0..5_000_000)
                .map(|i| {
                    let x = i as f64;
                    let y = if wave {
                        ((i % 1000) as f64 * 0.37).sin()
                    } else {
                        1.0e-1 * (-x / 2.0e6).exp() * (1.0 + 0.2 * (x * 0.37).sin())
                    };
                    [x, y]
                })
                .collect();
            let mut cache = DecimationCache::default();
            let ctx = egui::Context::default();
            let mut frame = |with_plot: bool| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let started = std::time::Instant::now();
                let mut output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if with_plot {
                            let line = cache.line("Cd", 0, series_mark(&points), || points.clone());
                            egui_plot::Plot::new("mon10_gpu").show(ui, |plot_ui| {
                                plot_ui
                                    .line(egui_plot::Line::new(egui_plot::PlotPoints::from(line)));
                            });
                        }
                    });
                });
                let ran = started.elapsed();
                let own = ran + probe.egui_frame_to_submit(&mut renderer, &ctx, &mut output);
                probe.wait();
                (own, started.elapsed())
            };
            let mut mean = |with_plot: bool| {
                frame(with_plot);
                frame(with_plot);
                let times: Vec<_> = (0..60).map(|_| frame(with_plot)).collect();
                (
                    times.iter().map(|t| t.0).sum::<std::time::Duration>() / 60,
                    times.iter().map(|t| t.1).sum::<std::time::Duration>() / 60,
                )
            };
            let empty = mean(false);
            let plot = mean(true);
            eprintln!(
                "MON-10.1 on {}, {label}: empty frame {:?}; with the 5,000,000-point plot ORION's share {:?} and the whole frame {:?} ({:.0} frames per second here)",
                probe.adapter_name,
                empty.1,
                plot.0,
                plot.1,
                1.0 / plot.1.as_secs_f64()
            );
            assert_eq!(cache.thinned(), 1);
            results.push((label, plot));
        }
        if !cfg!(debug_assertions) {
            for (label, plot) in &results {
                assert!(
                    plot.0.as_secs_f64() < 0.010,
                    "{label}: ORION's share {:?}",
                    plot.0
                );
            }
        }
    }

    #[test]
    fn test_mon_02_log_axis_labels_whole_decades_only() {
        assert_eq!(log_tick_label(-3.0), "1e-3");
        assert_eq!(log_tick_label(0.0), "1e0");
        assert_eq!(log_tick_label(-2.5), "");
        let marks = log_decade_marks(-6.3, 0.2);
        let values: Vec<f64> = marks.iter().map(|m| m.value).collect();
        assert_eq!(values, vec![-6.0, -5.0, -4.0, -3.0, -2.0, -1.0, 0.0]);
        assert!(log_decade_marks(-300.0, 0.0).len() <= 13);
        assert!(log_decade_marks(f64::NAN, 0.0).is_empty());
    }

    #[test]
    /// MON-11.1: 100 points of a 10,000-sample series, hovered anywhere within half an
    /// iteration of a sample, read back exactly the stored value at that iteration.
    fn test_mon_11_cursor_reads_back_100_stored_values_exactly() {
        let series: Vec<[f64; 2]> = (1..=10_000)
            .map(|i| {
                [
                    i as f64,
                    1.0e-3 * (-(i as f64) / 1234.5).exp() * (1.0 + 0.1 * (i as f64).sin()),
                ]
            })
            .collect();
        for k in 0..100 {
            let stored = series[k * 97 + 13];
            for offset in [-0.49, 0.0, 0.3] {
                let hit = nearest_sample(&series, stored[0] + offset).unwrap();
                assert_eq!(hit, stored);
                let label = exact_cursor_label("p", "Residual", XAxis::Iteration, hit);
                let shown: f64 = label.rsplit(' ').next().unwrap().parse().unwrap();
                assert_eq!(shown, stored[1], "{label}");
                assert!(label.starts_with(&format!("p\nIteration {}\n", stored[0] as i64)));
            }
        }
        assert_eq!(nearest_sample(&[], 3.0), None);
        assert_eq!(nearest_sample(&series, -5.0), Some(series[0]));
        assert_eq!(nearest_sample(&series, 1e9), Some(series[9_999]));
    }

    #[test]
    fn test_mon_11_cursor_label_shows_the_stored_residual() {
        let label = residual_cursor_label("Ux", XAxis::Iteration, 42.0, (3.25e-5f64).log10());
        assert_eq!(label, "Ux\nIteration 42\nResidual 3.2500e-5");
    }

    #[test]
    fn test_decimate_keeps_ends_spikes_and_bound() {
        let mut points: Vec<[f64; 2]> = (0..100_000).map(|i| [i as f64, 1.0]).collect();
        points[54_321][1] = 50.0;
        points[77_777][1] = -3.0;
        let out = decimate(&points, MAX_PLOTTED_POINTS);
        assert!(out.len() <= MAX_PLOTTED_POINTS);
        assert_eq!(out[0], points[0]);
        assert_eq!(*out.last().unwrap(), points[99_999]);
        assert!(out.contains(&[54_321.0, 50.0]));
        assert!(out.contains(&[77_777.0, -3.0]));
        assert!(out.windows(2).all(|w| w[0][0] < w[1][0]), "x order kept");
        // Short series are drawn as they are.
        assert_eq!(
            decimate(&points[..10], MAX_PLOTTED_POINTS),
            points[..10].to_vec()
        );
    }

    #[test]
    fn test_sync_appends_only_new_samples_and_resets_for_a_new_run() {
        let mut series = ResidualSeries::default();
        let mut samples: Vec<ResidualSample> = (1..=3).map(|i| sample(i, 2)).collect();
        series.sync(&samples);
        assert_eq!(series.full("f0").len(), 3);
        samples.push(sample(4, 3));
        series.sync(&samples);
        assert_eq!(series.full("f0").len(), 4);
        assert_eq!(series.full("f2"), &[[4.0, 1.0 / 7.0]]);
        assert_eq!(series.fields().len(), 3);
        // Another run (resumed from iteration 100): the old points are dropped.
        let other: Vec<ResidualSample> = (100..=101).map(|i| sample(i, 1)).collect();
        series.sync(&other);
        assert_eq!(series.full("f0").len(), 2);
        assert!(series.full("f2").is_empty());
    }

    /// MON-09: 20 variables over a long run (100,000 iterations — more than a 1-hour run
    /// produces) stay within the plot's bounds: at most 2,000 points per drawn line, and the
    /// cached series well under the 200 MB budget.
    #[test]
    fn test_mon09_twenty_variables_long_run_stays_bounded() {
        let mut series = ResidualSeries::default();
        let mut samples = Vec::new();
        for chunk in 0..10 {
            for i in 0..10_000 {
                samples.push(sample(chunk * 10_000 + i + 1, 20));
            }
            series.sync(&samples);
        }
        for field in series.fields() {
            assert!(series.plotted(&field).len() <= MAX_PLOTTED_POINTS);
            assert_eq!(series.full(&field).len(), 100_000);
        }
        assert!(
            series.memory_bytes() < 50 * 1024 * 1024,
            "{}",
            series.memory_bytes()
        );
    }
}
