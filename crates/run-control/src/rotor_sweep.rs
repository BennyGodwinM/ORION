//! ADV-23: a rotor sweep over tip speed ratio or advance ratio. One base case (a rotor in a
//! rotating zone, written by Case Setup) becomes one case per value: the rotation rate in
//! `constant/MRFProperties` and the freestream speed along the axis (`0/U`) are set so each case
//! has its own ratio. After the cases have run, `curve` reads each one's performance and gives
//! the power coefficient curve (a CSV table and an SVG plot).
//!
//! - Tip speed ratio `lambda = Omega R / V` (a turbine or a rotor in a stream): the freestream
//!   speed `V` is fixed, `Omega = lambda V / R`.
//! - Advance ratio `J = V / (n D)` (a propeller): the rotation rate `n` is fixed, `V = J n D`.
//! - Rotation rate (a stirrer or a fan with no stream): the values are `rpm`, `V` stays 0.

use crate::sweep::{generate_case_variants, SweepFile};
use post_processing::rotor_performance::{case_performance, RotorPerformance, RotorSetup};
use std::path::{Path, PathBuf};

/// The most cases a rotor sweep makes.
pub const MAX_CASES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepKind {
    TipSpeedRatio,
    AdvanceRatio,
    /// The values are rotation rates in rpm.
    RotationRate,
}

impl SweepKind {
    pub fn label(self) -> &'static str {
        match self {
            // not-ui-text: also makes a CSV column name
            SweepKind::TipSpeedRatio => "Tip speed ratio",
            // not-ui-text: also makes a CSV column name
            SweepKind::AdvanceRatio => "Advance ratio",
            // not-ui-text: also makes a CSV column name
            SweepKind::RotationRate => "Rotation rate (rpm)",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RotorSweep {
    pub kind: SweepKind,
    /// The values swept (distinct, positive).
    pub values: Vec<f64>,
    pub radius_m: f64,
    /// Held fixed: the freestream speed (m/s) for a tip speed ratio sweep, the rotation rate (rpm)
    /// for an advance ratio sweep; unused for a rotation rate sweep.
    pub fixed: f64,
}

/// One case of the sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct RotorCase {
    pub value: f64,
    pub omega_rad_s: f64,
    pub speed_m_s: f64,
}

impl RotorSweep {
    /// The cases: one per value, in the order given.
    pub fn plan(&self) -> Result<Vec<RotorCase>, String> {
        if self.values.is_empty() || self.values.len() > MAX_CASES {
            return Err(ui_text::tr!(
                "run_control.rotor_sweep.a_rotor_sweep_takes_1_to",
                MAX_CASES = MAX_CASES,
                values = self.values.len()
            ));
        }
        if self.values.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
            return Err(ui_text::tr!("run_control.rotor_sweep.every_sweep_value_must_be_a").into());
        }
        for (i, a) in self.values.iter().enumerate() {
            if self.values[..i].contains(a) {
                return Err(ui_text::tr!(
                    "run_control.rotor_sweep.the_value_appears_twice_which_would",
                    a = a
                ));
            }
        }
        if !(self.radius_m.is_finite() && self.radius_m > 0.0) {
            return Err(
                ui_text::tr!("run_control.rotor_sweep.the_rotor_radius_must_be_positive").into(),
            );
        }
        if self.kind != SweepKind::RotationRate && !(self.fixed.is_finite() && self.fixed > 0.0) {
            return Err(match self.kind {
                SweepKind::TipSpeedRatio => {
                    ui_text::tr!("run_control.rotor_sweep.enter_the_freestream_speed_m_s")
                }
                _ => ui_text::tr!("run_control.rotor_sweep.enter_the_rotation_rate_rpm_above"),
            }
            .into());
        }
        let rpm_to_rad = 2.0 * std::f64::consts::PI / 60.0;
        Ok(self
            .values
            .iter()
            .map(|&v| match self.kind {
                SweepKind::TipSpeedRatio => RotorCase {
                    value: v,
                    omega_rad_s: v * self.fixed / self.radius_m,
                    speed_m_s: self.fixed,
                },
                SweepKind::AdvanceRatio => {
                    let n = self.fixed / 60.0;
                    RotorCase {
                        value: v,
                        omega_rad_s: self.fixed * rpm_to_rad,
                        speed_m_s: v * n * 2.0 * self.radius_m,
                    }
                }
                SweepKind::RotationRate => RotorCase {
                    value: v,
                    omega_rad_s: v * rpm_to_rad,
                    speed_m_s: 0.0,
                },
            })
            .collect())
    }
}

/// `text` with the value of every `omega` entry set to `omega`; the number of entries changed.
fn set_omega(text: &str, omega: f64) -> (String, usize) {
    let mut count = 0;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("omega") && t.trim_end().ends_with(';') {
            let indent = &line[..line.len() - t.len()];
            let end = if line.ends_with('\n') { "\n" } else { "" };
            // not-ui-text: OpenFOAM dictionary text
            out.push_str(&format!("{indent}omega       {omega};{end}"));
            count += 1;
        } else {
            out.push_str(line);
        }
    }
    (out, count)
}

/// Writes one case per value into `output_dir/case-NNNN` (which must not exist yet) from the base
/// case, each with its rotation rate and freestream speed, and returns the folders and cases.
pub fn generate(
    base_case: &Path,
    output_dir: &Path,
    sweep: &RotorSweep,
) -> Result<Vec<(PathBuf, RotorCase)>, String> {
    let cases = sweep.plan()?;
    let mrf = base_case.join("constant/MRFProperties");
    let text = std::fs::read_to_string(&mrf).map_err(|_| {
        ui_text::tr!("run_control.rotor_sweep.the_base_case_has_no_constant").to_string()
    })?;
    let (_, zones) = set_omega(&text, 1.0);
    if zones != 1 {
        return Err(ui_text::tr!(
            "run_control.rotor_sweep.the_base_case_s_mrfproperties_has",
            zones = zones
        ));
    }
    let file = SweepFile {
        project_dir: output_dir.to_path_buf(),
        project_name: "rotor-sweep".into(),
        base_case: base_case.to_path_buf(),
        concurrency: 1,
        case_timeout: None,
        cores_per_case: 1,
        memory_cap: None,
        combinations: cases
            .iter()
            .map(|c| {
                let mut t = toml::Table::new();
                if c.speed_m_s > 0.0 {
                    t.insert("inlet_speed".into(), toml::Value::Float(c.speed_m_s));
                }
                t
            })
            .collect(),
    };
    let dirs = generate_case_variants(&file, output_dir).map_err(|e| e.0)?;
    let mut out = Vec::new();
    for (dir, case) in dirs.into_iter().zip(cases) {
        let path = dir.join("constant/MRFProperties");
        let (text, _) = set_omega(
            &std::fs::read_to_string(&path).map_err(|e| e.to_string())?,
            case.omega_rad_s,
        );
        std::fs::write(&path, text).map_err(|e| {
            ui_text::tr!(
                "run_control.rotor_sweep.could_not_write_the_rotation_rate",
                kind = e.kind()
            )
        })?;
        std::fs::write(
            dir.join("rotor_sweep.json"),
            format!(
                "{{\"kind\":\"{}\",\"value\":{},\"omega_rad_s\":{},\"speed_m_s\":{}}}\n",
                sweep.kind.label(),
                case.value,
                case.omega_rad_s,
                case.speed_m_s
            ),
        )
        .map_err(|e| {
            ui_text::tr!(
                "run_control.rotor_sweep.could_not_write_rotor_sweep_json",
                kind = e.kind()
            )
        })?;
        out.push((dir, case));
    }
    Ok(out)
}

/// One point of the curve.
#[derive(Clone, Debug, PartialEq)]
pub struct CurvePoint {
    pub case: String,
    pub value: f64,
    pub performance: RotorPerformance,
}

/// Reads every case of a sweep made by [`generate`] (the `case-NNNN` folders of `output_dir`)
/// and gives the performance of each, in value order.
pub fn curve(
    output_dir: &Path,
    sweep: &RotorSweep,
    blade_patches: &[String],
    origin: [f64; 3],
    axis: [f64; 3],
    density_kg_m3: f64,
) -> Result<Vec<CurvePoint>, String> {
    let cases = sweep.plan()?;
    let mut points = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let name = format!("case-{:04}", i + 1);
        let rotor = RotorSetup {
            radius_m: sweep.radius_m,
            omega_rad_s: case.omega_rad_s,
            axis,
            axial_speed_m_s: case.speed_m_s,
            density_kg_m3,
        };
        let performance = case_performance(&output_dir.join(&name), blade_patches, origin, &rotor)
            .map_err(|e| format!("{name}: {e}"))?;
        points.push(CurvePoint {
            case: name,
            value: case.value,
            performance,
        });
    }
    points.sort_by(|a, b| a.value.total_cmp(&b.value));
    Ok(points)
}

/// The curve as a table: the swept value, then thrust, torque, power, CT, CP and figure of merit.
pub fn curve_csv(kind: SweepKind, points: &[CurvePoint]) -> String {
    let mut s = format!(
        // not-ui-text: CSV header
        "case,{},thrust_N,torque_Nm,power_W,thrust_coefficient,power_coefficient,figure_of_merit\n",
        kind.label().to_lowercase().replace([' ', '(', ')'], "_")
    );
    for p in points {
        let f = &p.performance;
        s.push_str(&format!(
            "{},{},{:e},{:e},{:e},{:e},{:e},{:e}\n",
            p.case,
            p.value,
            f.thrust_n,
            f.torque_nm,
            f.power_w,
            f.thrust_coefficient,
            f.power_coefficient,
            f.figure_of_merit
        ));
    }
    s
}

/// A tick label: up to 3 decimals, trailing zeros dropped.
fn tick(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The power coefficient against the swept value as a stand-alone SVG plot: one marker per case,
/// joined by a line, with labelled axes.
pub fn curve_svg(kind: SweepKind, points: &[CurvePoint]) -> String {
    let (w, h, l, r, t, b) = (640.0, 400.0, 80.0, 40.0, 30.0, 60.0);
    let xs: Vec<f64> = points.iter().map(|p| p.value).collect();
    let ys: Vec<f64> = points
        .iter()
        .map(|p| p.performance.power_coefficient)
        .collect();
    let (x0, x1) = (
        xs.iter().cloned().fold(f64::INFINITY, f64::min),
        xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    let (mut y0, mut y1) = (
        ys.iter().cloned().fold(f64::INFINITY, f64::min).min(0.0),
        ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
    );
    if (y1 - y0).abs() < 1e-30 {
        y1 = y0 + 1.0;
    }
    if (x1 - x0).abs() < 1e-30 {
        y0 = y0.min(0.0);
    }
    let px = |x: f64| l + (x - x0) / (x1 - x0).max(1e-30) * (w - l - r);
    let py = |y: f64| h - b - (y - y0) / (y1 - y0) * (h - t - b);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"13\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n<text x=\"{}\" y=\"20\" text-anchor=\"middle\">Power coefficient against {}</text>\n",
        w / 2.0,
        kind.label().to_lowercase()
    );
    s.push_str(&format!(
        "<line x1=\"{l}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#222\"/>\n<line x1=\"{l}\" y1=\"{t}\" x2=\"{l}\" y2=\"{}\" stroke=\"#222\"/>\n",
        h - b,
        w - r,
        h - b,
        h - b
    ));
    for k in 0..=4 {
        let f = f64::from(k) / 4.0;
        let (xv, yv) = (x0 + f * (x1 - x0), y0 + f * (y1 - y0));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\">{yv:.2e}</text>\n",
            px(xv),
            h - b + 18.0,
            tick(xv),
            l - 6.0,
            py(yv) + 4.0
        ));
    }
    s.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n<text x=\"16\" y=\"{}\" text-anchor=\"middle\" transform=\"rotate(-90 16 {})\">Power coefficient CP</text>\n",
        (l + w - r) / 2.0,
        h - 14.0,
        kind.label(),
        (t + h - b) / 2.0,
        (t + h - b) / 2.0
    ));
    let poly: Vec<String> = points
        .iter()
        .map(|p| {
            format!(
                "{:.1},{:.1}",
                px(p.value),
                py(p.performance.power_coefficient)
            )
        })
        .collect();
    s.push_str(&format!(
        "<polyline points=\"{}\" fill=\"none\" stroke=\"#1f6feb\" stroke-width=\"2\"/>\n",
        poly.join(" ")
    ));
    for p in points {
        s.push_str(&format!(
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"#1f6feb\"/>\n",
            px(p.value),
            py(p.performance.power_coefficient)
        ));
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweep(kind: SweepKind, fixed: f64) -> RotorSweep {
        RotorSweep {
            kind,
            values: vec![2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
            radius_m: 0.5,
            fixed,
        }
    }

    #[test]
    fn adv_23_eight_values_make_eight_cases_with_the_right_ratios() {
        let tsr = sweep(SweepKind::TipSpeedRatio, 10.0).plan().unwrap();
        assert_eq!(tsr.len(), 8);
        for c in &tsr {
            assert!((c.omega_rad_s * 0.5 / c.speed_m_s - c.value).abs() < 1e-12);
            assert_eq!(c.speed_m_s, 10.0);
        }
        let adv = sweep(SweepKind::AdvanceRatio, 1200.0).plan().unwrap();
        for c in &adv {
            let n = c.omega_rad_s / (2.0 * std::f64::consts::PI);
            assert!((c.speed_m_s / (n * 1.0) - c.value).abs() < 1e-12);
        }
        let rpm = sweep(SweepKind::RotationRate, 0.0).plan().unwrap();
        assert!((rpm[0].omega_rad_s - 2.0 * 2.0 * std::f64::consts::PI / 60.0).abs() < 1e-12);
    }

    #[test]
    fn adv_23_bad_sweeps_name_the_fix() {
        let mut s = sweep(SweepKind::TipSpeedRatio, 10.0);
        s.values = vec![];
        assert!(s.plan().unwrap_err().contains("1 to 64"));
        let mut s = sweep(SweepKind::TipSpeedRatio, 10.0);
        s.values = vec![3.0, 3.0];
        assert!(s.plan().unwrap_err().contains("twice"));
        let s = sweep(SweepKind::TipSpeedRatio, 0.0);
        assert!(s.plan().unwrap_err().contains("freestream speed"));
        let s = sweep(SweepKind::AdvanceRatio, 0.0);
        assert!(s.plan().unwrap_err().contains("rotation rate"));
    }

    #[test]
    fn adv_23_omega_is_rewritten_inside_the_zone_entry() {
        let text = "MRF1\n{\n    cellZone rotor;\n    omega     104.72;\n}\n";
        let (out, n) = set_omega(text, 50.0);
        assert_eq!(n, 1);
        assert!(out.contains("omega       50;") && out.contains("cellZone rotor;"));
    }

    /// Eight cases are written, each with its own rotation rate and speed, and the curve of 8
    /// points is read back from forces output and plotted.
    #[test]
    fn adv_23_generate_and_curve_make_eight_cases_and_eight_points() {
        let root = std::env::temp_dir().join(format!("orion-rotor-sweep-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let base = root.join("base");
        for (path, text) in [
            ("constant/MRFProperties", "MRF1\n{\n    cellZone rotor;\n    omega     1;\n}\n"),
            (
                "0/U",
                "internalField   uniform (0 0 1);\nboundaryField\n{\n    inlet { type fixedValue; value uniform (0 0 1); }\n}\n",
            ),
            (
                "system/controlDict",
                "blade_forces\n{\n    type forces;\n    CofR (0 0 0);\n    rhoInf 1.2;\n}\n",
            ),
        ] {
            let p = base.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let spec = sweep(SweepKind::TipSpeedRatio, 10.0);
        let out = root.join("cases");
        let made = generate(&base, &out, &spec).unwrap();
        assert_eq!(made.len(), 8);
        let mrf = std::fs::read_to_string(made[2].0.join("constant/MRFProperties")).unwrap();
        // lambda 4, V 10, R 0.5: omega 80.
        assert!(mrf.contains("omega       80;"), "{mrf}");
        let u = std::fs::read_to_string(made[2].0.join("0/U")).unwrap();
        assert!(u.contains("10"), "{u}");
        // A forces output for each case: CP rises with lambda so the plot has a slope.
        for (i, (dir, case)) in made.iter().enumerate() {
            let d = dir.join("postProcessing/blade_forces/0");
            std::fs::create_dir_all(&d).unwrap();
            let torque = 0.5 * f64::from(i as u32 + 1);
            std::fs::write(
                d.join("force.dat"),
                "# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z\n1 0 0 10 0 0 10 0 0 0\n",
            )
            .unwrap();
            std::fs::write(
                d.join("moment.dat"),
                format!("# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z\n1 0 0 -{torque} 0 0 -{torque} 0 0 0\n"),
            )
            .unwrap();
            assert!(case.value > 0.0);
        }
        let points = curve(
            &out,
            &spec,
            &["blade".to_string()],
            [0.0; 3],
            [0.0, 0.0, 1.0],
            1.2,
        )
        .unwrap();
        assert_eq!(points.len(), 8);
        assert!(points.windows(2).all(|w| w[0].value < w[1].value));
        let csv = curve_csv(SweepKind::TipSpeedRatio, &points);
        assert_eq!(csv.lines().count(), 9);
        let svg = curve_svg(SweepKind::TipSpeedRatio, &points);
        assert_eq!(svg.matches("<circle").count(), 8);
        assert!(svg.contains("Power coefficient"));
        std::fs::remove_dir_all(&root).ok();
    }
}
