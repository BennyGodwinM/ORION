//! PST-14: line charts for the PDF report, drawn as PDF vector operators (axes, ticks, one
//! polyline per series, a legend) with the built-in Courier font, so the report needs no
//! image or font file. Series differ by colour and by dash pattern, so a black-and-white
//! print still tells them apart.

/// One plotted series.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSeries {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

/// A line chart of one or more series against a shared x axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    /// A logarithmic y axis (residuals); values that are not positive are not drawn.
    pub log_y: bool,
    pub series: Vec<ChartSeries>,
}

/// Charts per page and the height of each slot, in points (A4 page, 50-point margins).
pub const CHARTS_PER_PAGE: usize = 2;
pub const SLOT_HEIGHT: f32 = 371.0;
const PLOT_WIDTH: f32 = 430.0;
const PLOT_HEIGHT: f32 = 240.0;
const LEFT: f32 = 55.0;
const MAX_POINTS: usize = 600;
const LEGEND_ROWS: usize = 5;
const LEGEND_COLUMN: f32 = 235.0;
const LEGEND_NAME_CHARS: usize = 26;

const COLOURS: [[f32; 3]; 6] = [
    [0.12, 0.47, 0.71],
    [0.85, 0.37, 0.0],
    [0.17, 0.63, 0.17],
    [0.58, 0.40, 0.74],
    [0.55, 0.34, 0.29],
    [0.0, 0.0, 0.0],
];
const DASHES: [&str; 3] = ["[] 0", "[5 2] 0", "[1.5 2] 0"];

/// A tick label: plain for ordinary magnitudes, exponent form for very small or large ones.
pub fn tick_label(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-3..1e5).contains(&a) {
        return format!("{v:e}");
    }
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Round tick values covering `lo..hi` (about 5 of them) at 1, 2 or 5 times a power of ten.
pub fn linear_ticks(lo: f64, hi: f64) -> Vec<f64> {
    let span = hi - lo;
    if !(span.is_finite() && span > 0.0) {
        return vec![lo];
    }
    let raw = span / 5.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let first = (lo / step).ceil();
    (0..)
        // Rounded to 12 digits so 3 x 0.2 is 0.6, not 0.6000000000000001.
        .map(|i| {
            format!("{:.11e}", (first + i as f64) * step)
                .parse()
                .unwrap_or(0.0)
        })
        .take_while(|t| *t <= hi + step * 1e-9)
        .collect()
}

/// The decades (powers of ten) inside `lo..hi`, thinned to at most 8.
pub fn log_ticks(lo: f64, hi: f64) -> Vec<f64> {
    let (a, b) = (lo.log10().ceil() as i32, hi.log10().floor() as i32);
    let stride = ((b - a + 1) as usize).div_ceil(8).max(1);
    (a..=b).step_by(stride).map(|e| 10f64.powi(e)).collect()
}

fn escape(text: &str) -> String {
    crate::pdf::escape_text(text)
}

/// The finite (and, for a log axis, positive) points of a series, thinned to `MAX_POINTS`.
fn usable(points: &[[f64; 2]], log_y: bool) -> Vec<[f64; 2]> {
    let kept: Vec<[f64; 2]> = points
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite() && (!log_y || p[1] > 0.0))
        .collect();
    if kept.len() <= MAX_POINTS {
        return kept;
    }
    let step = kept.len().div_ceil(MAX_POINTS);
    let mut out: Vec<[f64; 2]> = kept.iter().copied().step_by(step).collect();
    if out.last() != kept.last() {
        out.push(*kept.last().unwrap());
    }
    out
}

fn text_at(out: &mut String, size: f32, x: f32, y: f32, text: &str) {
    out.push_str(&format!(
        // not-ui-text: PDF syntax
        "BT /F1 {size} Tf {x:.2} {y:.2} Td ({}) Tj ET\n",
        escape(text)
    ));
}

/// The content-stream operators of `chart` in the slot whose top edge is at `top` (page
/// coordinates, y up).
pub fn chart_operators(chart: &Chart, left: f32, top: f32) -> String {
    let mut out = String::new();
    let series: Vec<(&ChartSeries, Vec<[f64; 2]>)> = chart
        .series
        .iter()
        .map(|s| (s, usable(&s.points, chart.log_y)))
        .collect();
    text_at(&mut out, 9.0, left, top - 9.0, &chart.title);
    let x0 = left + LEFT;
    let y_top = top - 22.0;
    let y_bottom = y_top - PLOT_HEIGHT;
    let all: Vec<[f64; 2]> = series.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    out.push_str("0.6 G 0.5 w\n");
    out.push_str(&format!(
        // not-ui-text: PDF syntax
        "{x0:.2} {y_bottom:.2} {PLOT_WIDTH} {PLOT_HEIGHT} re S\n"
    ));
    if all.is_empty() {
        text_at(
            &mut out,
            8.0,
            x0 + 10.0,
            y_top - PLOT_HEIGHT / 2.0,
            ui_text::tr!("post_processing.pdf_chart.no_data_for_this_chart"),
        );
        return out;
    }
    let fold = |f: fn(f64, f64) -> f64, i: usize, init: f64| all.iter().map(|p| p[i]).fold(init, f);
    let (mut x_lo, mut x_hi) = (
        fold(f64::min, 0, f64::INFINITY),
        fold(f64::max, 0, f64::NEG_INFINITY),
    );
    let (mut y_lo, mut y_hi) = (
        fold(f64::min, 1, f64::INFINITY),
        fold(f64::max, 1, f64::NEG_INFINITY),
    );
    if x_hi <= x_lo {
        x_lo -= 0.5;
        x_hi += 0.5;
    }
    let to_y = |v: f64| if chart.log_y { v.log10() } else { v };
    if chart.log_y {
        // Whole decades around the data.
        y_lo = 10f64.powf(y_lo.log10().floor());
        y_hi = 10f64.powf(y_hi.log10().ceil());
        if y_hi <= y_lo {
            y_hi = y_lo * 10.0;
        }
    } else if y_hi <= y_lo {
        let pad = y_lo.abs().max(1.0) * 0.5;
        y_lo -= pad;
        y_hi += pad;
    }
    let (ty_lo, ty_hi) = (to_y(y_lo), to_y(y_hi));
    let px = |x: f64| x0 + ((x - x_lo) / (x_hi - x_lo)) as f32 * PLOT_WIDTH;
    let py = |y: f64| y_bottom + ((to_y(y) - ty_lo) / (ty_hi - ty_lo)) as f32 * PLOT_HEIGHT;
    // Ticks, grid lines and their labels.
    out.push_str("0.85 G 0.3 w\n");
    let x_ticks = linear_ticks(x_lo, x_hi);
    let y_ticks = if chart.log_y {
        log_ticks(y_lo, y_hi)
    } else {
        linear_ticks(y_lo, y_hi)
    };
    for t in &x_ticks {
        let x = px(*t);
        out.push_str(&format!("{x:.2} {y_bottom:.2} m {x:.2} {y_top:.2} l S\n"));
    }
    for t in &y_ticks {
        let y = py(*t);
        out.push_str(&format!(
            "{x0:.2} {y:.2} m {:.2} {y:.2} l S\n",
            x0 + PLOT_WIDTH
        ));
    }
    for t in &x_ticks {
        let label = tick_label(*t);
        let half = label.len() as f32 * 2.4;
        text_at(&mut out, 8.0, px(*t) - half, y_bottom - 11.0, &label);
    }
    for t in &y_ticks {
        let label = tick_label(*t);
        let width = label.len() as f32 * 4.8;
        text_at(&mut out, 8.0, x0 - 4.0 - width, py(*t) - 3.0, &label);
    }
    text_at(
        &mut out,
        8.0,
        x0 + PLOT_WIDTH / 2.0 - chart.x_label.len() as f32 * 2.4,
        y_bottom - 24.0,
        &chart.x_label,
    );
    // The y label runs up the left edge.
    out.push_str(&format!(
        // not-ui-text: PDF syntax
        "BT /F1 8 Tf 0 1 -1 0 {:.2} {:.2} Tm ({}) Tj ET\n",
        left + 8.0,
        y_bottom + PLOT_HEIGHT / 2.0 - chart.y_label.len() as f32 * 2.4,
        escape(&chart.y_label)
    ));
    // Series, clipped to the plot box.
    out.push_str(&format!(
        // not-ui-text: PDF syntax
        "q {x0:.2} {y_bottom:.2} {PLOT_WIDTH} {PLOT_HEIGHT} re W n 0.9 w\n"
    ));
    for (i, (_, points)) in series.iter().enumerate() {
        let [r, g, b] = COLOURS[i % COLOURS.len()];
        out.push_str(&format!(
            // not-ui-text: PDF syntax
            "{r} {g} {b} RG {} d\n",
            DASHES[(i / COLOURS.len() + i % 2) % DASHES.len()]
        ));
        for (k, p) in points.iter().enumerate() {
            let op = if k == 0 { "m" } else { "l" };
            out.push_str(&format!("{:.2} {:.2} {op}\n", px(p[0]), py(p[1])));
        }
        if points.len() == 1 {
            // A lone point is a short tick so it shows.
            let (x, y) = (px(points[0][0]), py(points[0][1]));
            out.push_str(&format!(
                "{:.2} {y:.2} m {:.2} {y:.2} l\n",
                x - 2.0,
                x + 2.0
            ));
        }
        out.push_str("S\n");
    }
    out.push_str("Q\n");
    // Legend: a swatch line and the name, in columns.
    let legend_top = y_bottom - 38.0;
    for (i, (s, _)) in series.iter().enumerate().take(2 * LEGEND_ROWS) {
        let (col, row) = (i / LEGEND_ROWS, i % LEGEND_ROWS);
        let x = x0 + col as f32 * LEGEND_COLUMN;
        let y = legend_top - row as f32 * 10.0;
        let [r, g, b] = COLOURS[i % COLOURS.len()];
        out.push_str(&format!(
            // not-ui-text: PDF syntax
            "{r} {g} {b} RG {} d 0.9 w {x:.2} {:.2} m {:.2} {:.2} l S [] 0 d\n",
            DASHES[(i / COLOURS.len() + i % 2) % DASHES.len()],
            y + 2.5,
            x + 18.0,
            y + 2.5
        ));
        let name: String = s.name.chars().take(LEGEND_NAME_CHARS).collect();
        text_at(&mut out, 8.0, x + 23.0, y, &name);
    }
    if series.len() > 2 * LEGEND_ROWS {
        let extra = series.len() - 2 * LEGEND_ROWS;
        text_at(
            &mut out,
            8.0,
            x0,
            legend_top - LEGEND_ROWS as f32 * 10.0,
            &ui_text::tr!(
                "post_processing.pdf_chart.more_series_not_shown",
                extra = extra
            ),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(log_y: bool) -> Chart {
        Chart {
            title: "Residuals (initial)".into(),
            x_label: "Iteration".into(),
            y_label: "Initial residual".into(),
            log_y,
            series: vec![
                ChartSeries {
                    name: "Ux".into(),
                    points: (1..=100).map(|i| [i as f64, 1.0 / i as f64]).collect(),
                },
                ChartSeries {
                    name: "p".into(),
                    points: vec![[1.0, 0.5], [2.0, f64::NAN], [3.0, 0.0], [4.0, 0.01]],
                },
            ],
        }
    }

    #[test]
    fn ticks_are_round_numbers_covering_the_range() {
        assert_eq!(
            linear_ticks(0.0, 100.0),
            vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(linear_ticks(0.0, 1.0), vec![0.0, 0.2, 0.4, 0.6, 0.8, 1.0]);
        let t = linear_ticks(-3.0, 7.0);
        assert!(t.first().unwrap() >= &-3.0 && t.last().unwrap() <= &7.0 && t.len() >= 3);
        assert_eq!(log_ticks(3e-6, 0.8), vec![1e-5, 1e-4, 1e-3, 1e-2, 1e-1]);
        assert_eq!(tick_label(0.25), "0.25");
        assert_eq!(tick_label(1500.0), "1500");
        assert_eq!(tick_label(1e-5), "1e-5");
        assert_eq!(tick_label(0.0), "0");
    }

    #[test]
    fn a_log_chart_draws_axes_series_and_legend_and_skips_non_positive_values() {
        let ops = chart_operators(&chart(true), 50.0, 800.0);
        assert!(ops.contains("(Residuals \\(initial\\)) Tj"));
        assert!(ops.contains(" re S\n"), "the plot box");
        assert!(
            ops.contains("(0.01) Tj") && ops.contains("(0.1) Tj"),
            "decade ticks"
        );
        assert!(ops.contains("(Ux) Tj") && ops.contains("(p) Tj"), "legend");
        // Ux has 100 points (one `m`, 99 `l`); p keeps 2 positive finite ones.
        assert_eq!(ops.matches(" m\n").count(), 2);
        assert_eq!(ops.matches(" l\n").count(), 99 + 1);
        assert!(!ops.contains("NaN") && !ops.contains("inf"));
    }

    #[test]
    fn an_empty_chart_says_so_and_a_flat_one_still_draws() {
        let empty = Chart {
            series: Vec::new(),
            ..chart(false)
        };
        assert!(chart_operators(&empty, 50.0, 800.0).contains("No data for this chart."));
        let flat = Chart {
            series: vec![ChartSeries {
                name: "c".into(),
                points: vec![[1.0, 5.0], [2.0, 5.0]],
            }],
            ..chart(false)
        };
        let ops = chart_operators(&flat, 50.0, 800.0);
        assert!(!ops.contains("NaN") && !ops.contains("inf"), "{ops}");
        assert!(ops.contains(" l\n"));
    }

    #[test]
    fn long_series_are_thinned_but_keep_the_last_point() {
        let points: Vec<[f64; 2]> = (0..5000).map(|i| [i as f64, (i % 7) as f64]).collect();
        let kept = usable(&points, false);
        assert!(kept.len() <= MAX_POINTS + 1);
        assert_eq!(kept.last(), points.last());
    }
}
