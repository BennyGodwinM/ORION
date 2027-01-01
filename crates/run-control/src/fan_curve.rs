//! ADV-24: a fan or pump curve, the pressure rise against the volume flow.
//!
//! Each operating point is one solved case of a flow sweep: the volume flow is the flux through
//! the inlet patch and the pressure rise is read between the inlet and outlet patches from the
//! area averages of `p` (the `surfaceAverage_<patch>` outputs, MON-06) and the bulk velocities
//! (`flow_balance`). Three rises are given: the total pressure rise `(p + rho V^2 / 2)` out minus
//! in, the static rise, and the total-to-static rise (static pressure out minus total pressure in),
//! which is what an inlet-chamber test (ISO 5801) measures for a fan that blows to the open air.
//!
//! The published curve of the benchmark fan FAN-01 (Zenodo 10.5281/zenodo.8418341, CC BY 4.0) is
//! built in as [`FAN_01_CSV`], and [`compare`] gives the deviation of a computed curve from it.

use post_processing::flow_balance::{flow_balance, pressure_loss};
use std::path::Path;

/// The measured characteristic of the benchmark fan FAN-01 (flow in m3/s, total-to-static rise
/// in Pa), with its source in the header.
pub const FAN_01_CSV: &str = include_str!("../data/fan-01-characteristic.csv");

/// One operating point.
#[derive(Clone, Debug, PartialEq)]
pub struct FanPoint {
    pub case: String,
    /// The volume flow through the inlet, m3/s (positive).
    pub flow_m3_s: f64,
    /// Total pressure out minus total pressure in, Pa.
    pub total_rise_pa: f64,
    /// Static pressure out minus static pressure in, Pa.
    pub static_rise_pa: f64,
    /// Static pressure out minus total pressure in, Pa.
    pub total_to_static_rise_pa: f64,
}

/// The operating point of the solved case in `case_dir`, between patches `inlet` and `outlet`.
/// `density` converts the kinematic pressure of an incompressible solver (`kinematic` true) to Pa.
pub fn point(
    case_dir: &Path,
    label: &str,
    inlet: &str,
    outlet: &str,
    density: f64,
    kinematic: bool,
) -> Result<FanPoint, String> {
    let balance = flow_balance(case_dir, 1.0)?;
    let loss = pressure_loss(case_dir, &balance, inlet, outlet, density, kinematic)?;
    let out = balance
        .patches
        .iter()
        .find(|p| p.name == outlet)
        .ok_or_else(|| {
            ui_text::tr!(
                "run_control.fan_curve.the_case_has_no_open_patch",
                outlet = outlet
            )
        })?;
    let inn = balance
        .patches
        .iter()
        .find(|p| p.name == inlet)
        .ok_or_else(|| {
            ui_text::tr!(
                "run_control.fan_curve.the_case_has_no_open_patch_2",
                inlet = inlet
            )
        })?;
    let head_out = 0.5 * density * (out.volume_flow.abs() / out.area_m2).powi(2);
    Ok(FanPoint {
        case: label.to_string(),
        flow_m3_s: inn.volume_flow.abs(),
        total_rise_pa: -loss.total_drop_pa,
        static_rise_pa: -loss.static_drop_pa,
        // total_drop = (p_in + head_in) - (p_out + head_out), so p_out - (p_in + head_in) is
        // -total_drop - head_out.
        total_to_static_rise_pa: -loss.total_drop_pa - head_out,
    })
}

/// The reference curve in `text` (`flow,rise` rows; `#` lines and the header row are skipped), in
/// flow order. The error names the line.
pub fn parse_reference(text: &str) -> Result<Vec<(f64, f64)>, String> {
    let mut rows = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split(',');
        let (a, b) = (cols.next(), cols.next());
        match (
            a.and_then(|v| v.trim().parse::<f64>().ok()),
            b.and_then(|v| v.trim().parse::<f64>().ok()),
        ) {
            (Some(q), Some(dp)) => rows.push((q, dp)),
            _ if rows.is_empty() => {} // the header row
            _ => {
                return Err(ui_text::tr!(
                    "run_control.fan_curve.line_of_the_reference_curve_is",
                    i = i + 1
                ))
            }
        }
    }
    if rows.len() < 2 {
        return Err(
            ui_text::tr!("run_control.fan_curve.the_reference_curve_needs_at_least").into(),
        );
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(rows)
}

/// The reference curve at `q` by linear interpolation, or `None` outside its flow range.
pub fn interpolate(reference: &[(f64, f64)], q: f64) -> Option<f64> {
    let (first, last) = (reference.first()?, reference.last()?);
    if q < first.0 || q > last.0 {
        return None;
    }
    let i = reference
        .partition_point(|r| r.0 <= q)
        .clamp(1, reference.len() - 1);
    let (a, b) = (reference[i - 1], reference[i]);
    Some(a.1 + (b.1 - a.1) * (q - a.0) / (b.0 - a.0))
}

/// One computed point against the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Deviation {
    pub flow_m3_s: f64,
    pub computed_pa: f64,
    pub reference_pa: f64,
    /// `(computed - reference) / reference`, percent.
    pub percent: f64,
}

/// Every computed total-to-static rise against the reference at the same flow, and the largest
/// deviation. Points outside the reference's flow range are left out.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub rows: Vec<Deviation>,
    pub max_abs_percent: f64,
}

pub fn compare(points: &[FanPoint], reference: &[(f64, f64)]) -> Result<Comparison, String> {
    let rows: Vec<Deviation> = points
        .iter()
        .filter_map(|p| {
            let r = interpolate(reference, p.flow_m3_s).filter(|r| r.abs() > 1e-9)?;
            Some(Deviation {
                flow_m3_s: p.flow_m3_s,
                computed_pa: p.total_to_static_rise_pa,
                reference_pa: r,
                percent: (p.total_to_static_rise_pa - r) / r * 100.0,
            })
        })
        .collect();
    if rows.is_empty() {
        return Err(ui_text::tr!("run_control.fan_curve.no_computed_point_lies_inside_the").into());
    }
    let max = rows.iter().map(|d| d.percent.abs()).fold(0.0, f64::max);
    Ok(Comparison {
        rows,
        max_abs_percent: max,
    })
}

/// The curve as a table, flow ascending.
pub fn curve_csv(points: &[FanPoint]) -> String {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.flow_m3_s.total_cmp(&b.flow_m3_s));
    let mut s = String::from(
        // not-ui-text: CSV header
        "case,flow_m3_s,total_pressure_rise_Pa,static_pressure_rise_Pa,total_to_static_rise_Pa\n",
    );
    for p in &sorted {
        s.push_str(&format!(
            "{},{:e},{:e},{:e},{:e}\n",
            p.case, p.flow_m3_s, p.total_rise_pa, p.static_rise_pa, p.total_to_static_rise_pa
        ));
    }
    s
}

/// An axis range that starts and ends on round numbers (4 steps of 1, 2, 2.5 or 5 times a power
/// of ten) and holds `lo` to `hi`.
fn nice_range(lo: f64, hi: f64) -> (f64, f64) {
    let span = if hi > lo { hi - lo } else { 1.0 };
    let raw = span / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let a = (lo / step).floor() * step;
    let b = ((hi / step).ceil() * step).max(a + step);
    (a, b)
}

/// A tick label: up to 3 decimals, trailing zeros dropped.
fn tick(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The curve as a stand-alone SVG plot: the total pressure rise against the volume flow, one
/// marker per case (joined by a line), and the reference curve (dashed grey) when given.
pub fn curve_svg(points: &[FanPoint], reference: Option<&[(f64, f64)]>) -> String {
    let (w, h, l, r, t, b) = (640.0, 400.0, 80.0, 40.0, 30.0, 60.0);
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.flow_m3_s.total_cmp(&b.flow_m3_s));
    let mut xs: Vec<f64> = sorted.iter().map(|p| p.flow_m3_s).collect();
    let mut ys: Vec<f64> = sorted.iter().map(|p| p.total_to_static_rise_pa).collect();
    if let Some(rf) = reference {
        xs.extend(rf.iter().map(|p| p.0));
        ys.extend(rf.iter().map(|p| p.1));
    }
    let lo = |v: &[f64]| v.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let (x0, x1) = nice_range(lo(&xs).min(0.0), hi(&xs).max(1e-9));
    let (y0, y1) = nice_range(lo(&ys).min(0.0), hi(&ys));
    let px = |x: f64| l + (x - x0) / (x1 - x0) * (w - l - r);
    let py = |y: f64| h - b - (y - y0) / (y1 - y0) * (h - t - b);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"13\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n<text x=\"{}\" y=\"20\" text-anchor=\"middle\">Total-to-static pressure rise against flow</text>\n",
        w / 2.0
    );
    s.push_str(&format!(
        "<line x1=\"{l}\" y1=\"{0}\" x2=\"{1}\" y2=\"{0}\" stroke=\"#222\"/>\n<line x1=\"{l}\" y1=\"{t}\" x2=\"{l}\" y2=\"{0}\" stroke=\"#222\"/>\n",
        h - b,
        w - r
    ));
    for k in 0..=4 {
        let f = f64::from(k) / 4.0;
        let (xv, yv) = (x0 + f * (x1 - x0), y0 + f * (y1 - y0));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>\n",
            px(xv),
            h - b + 18.0,
            tick(xv),
            l - 6.0,
            py(yv) + 4.0,
            tick(yv)
        ));
    }
    s.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">Volume flow (m3/s)</text>\n<text x=\"16\" y=\"{2}\" text-anchor=\"middle\" transform=\"rotate(-90 16 {2})\">Pressure rise (Pa)</text>\n",
        (l + w - r) / 2.0,
        h - 14.0,
        (t + h - b) / 2.0
    ));
    let path = |pts: &[(f64, f64)]| {
        pts.iter()
            .map(|&(x, y)| format!("{:.1},{:.1}", px(x), py(y)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    if let Some(rf) = reference {
        s.push_str(&format!(
            "<polyline points=\"{}\" fill=\"none\" stroke=\"#888888\" stroke-width=\"2\" stroke-dasharray=\"6 4\"/>\n<text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#666666\">dashed: published curve</text>\n<text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#1f5fbf\">solid: computed</text>\n",
            path(rf),
            w - r - 10.0,
            t + 14.0,
            w - r - 10.0,
            t + 32.0
        ));
    }
    let own: Vec<(f64, f64)> = sorted
        .iter()
        .map(|p| (p.flow_m3_s, p.total_to_static_rise_pa))
        .collect();
    s.push_str(&format!(
        "<polyline points=\"{}\" fill=\"none\" stroke=\"#1f5fbf\" stroke-width=\"2\"/>\n",
        path(&own)
    ));
    for &(x, y) in &own {
        s.push_str(&format!(
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"#1f5fbf\"/>\n",
            px(x),
            py(y)
        ));
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(q: f64, dp: f64) -> FanPoint {
        FanPoint {
            case: "x".into(),
            flow_m3_s: q,
            total_rise_pa: dp,
            static_rise_pa: dp,
            total_to_static_rise_pa: dp,
        }
    }

    #[test]
    fn adv_24_the_built_in_reference_is_the_published_curve() {
        let r = parse_reference(FAN_01_CSV).unwrap();
        assert_eq!(r.len(), 20);
        // The measured design point: 126.5 Pa at 1.4 m3/s (arXiv:2211.12014).
        let at = interpolate(&r, 1.4).unwrap();
        assert!((at - 126.5).abs() < 0.3, "{at}");
        assert!(interpolate(&r, 0.05).is_none() && interpolate(&r, 2.5).is_none());
    }

    #[test]
    fn adv_24_deviation_is_measured_against_the_interpolated_reference() {
        let r: Vec<(f64, f64)> = vec![(0.0, 100.0), (1.0, 60.0), (2.0, 0.0)];
        // At q = 0.5 the reference is 80; a computed 84 is +5 percent.
        let c = compare(&[p(0.5, 84.0), p(5.0, 1.0)], &r).unwrap();
        assert_eq!(c.rows.len(), 1, "a point outside the reference is left out");
        assert!((c.rows[0].percent - 5.0).abs() < 1e-9);
        assert!((c.max_abs_percent - 5.0).abs() < 1e-9);
        assert!(compare(&[p(9.0, 1.0)], &r)
            .unwrap_err()
            .contains("flow range"));
    }

    #[test]
    fn adv_24_csv_and_svg_hold_every_point_and_the_reference() {
        let pts = [p(1.0, 50.0), p(0.5, 80.0), p(1.5, 20.0)];
        let csv = curve_csv(&pts);
        assert_eq!(csv.lines().count(), 4);
        assert!(
            csv.lines().nth(1).unwrap().contains("5e-1"),
            "flow ascending"
        );
        let r = parse_reference(FAN_01_CSV).unwrap();
        let svg = curve_svg(&pts, Some(&r));
        assert_eq!(svg.matches("<circle").count(), 3);
        assert!(svg.contains("stroke-dasharray") && svg.contains("published curve"));
        assert!(!curve_svg(&pts, None).contains("published curve"));
    }

    #[test]
    fn adv_24_a_reference_line_that_is_not_numbers_names_the_line() {
        let e = parse_reference("flow,rise\n0.1,50\n0.2,abc\n").unwrap_err();
        assert!(e.contains("Line 3"), "{e}");
    }
}
