//! FAA-10: a load-case template from a flight envelope. The user enters the design speeds
//! (equivalent airspeed), the load factors, optional gust load-factor increments and the
//! altitudes; the template gives the corner points of the manoeuvre and gust envelopes at each
//! altitude as flow conditions (true airspeed, Mach number, dynamic pressure) with the label of
//! the envelope point, ready to become the cases of a study.
//!
//! The corner points follow the usual layout of a V-n diagram. Whether they are the points a
//! certification basis names is for the user to check against that basis.
//!
//! | Point | Speed | Load factor |
//! |-------|-------|-------------|
//! | A | V_A | n_max |
//! | D | V_D | n_max |
//! | E | V_D | 0 |
//! | F | V_C | n_min |
//! | gust `X+` | gust speed X | 1 + delta n |
//! | gust `X-` | gust speed X | 1 - delta n |

use crate::matrix::MAX_CASES;
use case_writer::atmosphere::standard_atmosphere;

/// A gust corner: the speed it is flown at and the load-factor increment the gust gives there.
#[derive(Clone, Debug, PartialEq)]
pub struct GustPoint {
    /// The point's name (`B`, `C`, `D`): the label reads `Gust B+` and `Gust B-`.
    pub name: String,
    /// Equivalent airspeed, m/s.
    pub eas_mps: f64,
    /// The load-factor increment (positive).
    pub delta_n: f64,
}

/// FAA-10: how lift turns a load factor into an angle of attack. `CL = n W/S / q` and
/// `alpha = alpha_zero_lift + CL / CL_alpha`, a linear lift curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiftModel {
    /// Weight over reference area at the load case's mass, Pa (N/m2).
    pub wing_loading_pa: f64,
    /// The lift-curve slope, per degree (about 0.1 for a thin wing, MIL-08 gives it).
    pub cl_alpha_per_deg: f64,
    /// The angle of attack at zero lift, degrees (0 for a symmetric section).
    pub alpha_zero_lift_deg: f64,
}

/// What the user enters.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    /// Design manoeuvring speed V_A, design cruise speed V_C and design dive speed V_D,
    /// equivalent airspeed, m/s.
    pub v_a_mps: f64,
    pub v_c_mps: f64,
    pub v_d_mps: f64,
    /// The positive limit load factor (above 1) and the negative one (below 0).
    pub n_max: f64,
    pub n_min: f64,
    pub gust: Vec<GustPoint>,
    /// The altitudes (geometric, m) every corner is flown at.
    pub altitudes_m: Vec<f64>,
    /// With a lift model each case has the lift coefficient and angle of attack its load factor
    /// needs; without one the cases give only the flow condition.
    pub lift: Option<LiftModel>,
}

/// One case of the template.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvelopeCase {
    /// The envelope point (`A`, `Gust C+`).
    pub point: String,
    /// The case label: the point, altitude and load factor.
    pub label: String,
    pub altitude_m: f64,
    pub eas_mps: f64,
    pub tas_mps: f64,
    pub mach: f64,
    /// Dynamic pressure, Pa (`0.5 rho0 EAS^2`).
    pub q_pa: f64,
    pub load_factor: f64,
    /// With a lift model: the lift coefficient `n W/S / q` and the angle of attack it needs.
    pub cl_required: Option<f64>,
    pub alpha_deg: Option<f64>,
}

/// The corner points without altitude: name, equivalent airspeed, load factor.
pub fn corner_points(e: &Envelope) -> Vec<(String, f64, f64)> {
    let mut points = vec![
        ("A".to_string(), e.v_a_mps, e.n_max),
        ("D".to_string(), e.v_d_mps, e.n_max),
        ("E".to_string(), e.v_d_mps, 0.0),
        ("F".to_string(), e.v_c_mps, e.n_min),
    ];
    for g in &e.gust {
        points.push((format!("Gust {}+", g.name), g.eas_mps, 1.0 + g.delta_n));
        points.push((format!("Gust {}-", g.name), g.eas_mps, 1.0 - g.delta_n));
    }
    points
}

fn check(e: &Envelope) -> Result<(), String> {
    let positive = |name: &str, v: f64| {
        if v.is_finite() && v > 0.0 {
            Ok(())
        } else {
            Err(format!(
                "{name} must be a speed above 0 m/s. Enter the design speed as an equivalent \
                 airspeed in m/s."
            ))
        }
    };
    positive("V_A", e.v_a_mps)?;
    positive("V_C", e.v_c_mps)?;
    positive("V_D", e.v_d_mps)?;
    if e.v_a_mps > e.v_d_mps || e.v_c_mps > e.v_d_mps {
        return Err(
            "V_D is the highest design speed. Enter a V_D at least as high as V_A and V_C."
                .to_string(),
        );
    }
    if !(e.n_max.is_finite() && e.n_max > 1.0) {
        return Err(
            "The positive limit load factor must be above 1. Enter it, for example 2.5."
                .to_string(),
        );
    }
    if !(e.n_min.is_finite() && e.n_min < 0.0) {
        return Err(
            "The negative limit load factor must be below 0. Enter it, for example -1.".to_string(),
        );
    }
    for g in &e.gust {
        if g.name.trim().is_empty() {
            return Err("A gust point has no name. Name it for its speed, for example C.".into());
        }
        positive(&format!("Gust {} speed", g.name), g.eas_mps)?;
        if !(g.delta_n.is_finite() && g.delta_n > 0.0) {
            return Err(format!(
                "Gust {} needs a load-factor increment above 0. Enter delta n, for example 0.8.",
                g.name
            ));
        }
    }
    if let Some(l) = &e.lift {
        if !(l.wing_loading_pa.is_finite() && l.wing_loading_pa > 0.0) {
            return Err(
                "The wing loading must be above 0 Pa. Enter weight over reference area \
                        in N/m2."
                    .to_string(),
            );
        }
        if !(l.cl_alpha_per_deg.is_finite() && l.cl_alpha_per_deg > 0.0) {
            return Err(
                "The lift-curve slope must be above 0 per degree. Enter it, for example \
                        0.1."
                    .to_string(),
            );
        }
        if !l.alpha_zero_lift_deg.is_finite() {
            return Err("The zero-lift angle is not a number. Enter it in degrees.".to_string());
        }
    }
    if e.altitudes_m.is_empty() {
        return Err("The envelope has no altitude. Enter at least one altitude in metres.".into());
    }
    for (i, h) in e.altitudes_m.iter().enumerate() {
        standard_atmosphere(*h)?;
        if e.altitudes_m[..i].contains(h) {
            return Err(format!(
                "The altitude {h} m is listed twice. List each altitude once."
            ));
        }
    }
    Ok(())
}

/// The cases of the envelope: every corner point at every altitude, altitude by altitude, in the
/// order of [`corner_points`]. The error names the problem and the fix.
pub fn cases(e: &Envelope) -> Result<Vec<EnvelopeCase>, String> {
    check(e)?;
    let points = corner_points(e);
    if points.len() * e.altitudes_m.len() > MAX_CASES {
        return Err(format!(
            "The envelope would make more than {MAX_CASES} cases. Use fewer altitudes."
        ));
    }
    let rho0 = standard_atmosphere(0.0)?.density_kg_m3;
    let mut out = Vec::new();
    for &h in &e.altitudes_m {
        let air = standard_atmosphere(h)?;
        for (point, eas, n) in &points {
            // The equivalent airspeed is the true airspeed at sea-level density's dynamic pressure.
            let tas = eas * (rho0 / air.density_kg_m3).sqrt();
            let q = 0.5 * rho0 * eas * eas;
            let cl = e.lift.map(|l| n * l.wing_loading_pa / q);
            let alpha = e
                .lift
                .zip(cl)
                .map(|(l, cl)| l.alpha_zero_lift_deg + cl / l.cl_alpha_per_deg);
            out.push(EnvelopeCase {
                point: point.clone(),
                label: format!(
                    "{point} at {} m, n = {}",
                    crate::parameters::format_number(h),
                    crate::parameters::format_number(*n)
                ),
                altitude_m: h,
                eas_mps: *eas,
                tas_mps: tas,
                mach: tas / air.speed_of_sound_mps,
                q_pa: q,
                load_factor: *n,
                cl_required: cl,
                alpha_deg: alpha,
            });
        }
    }
    Ok(out)
}

/// The template as CSV: `label,point,altitude_m,eas_mps,tas_mps,mach,q_pa,load_factor,cl_required,
/// alpha_deg` (the last two empty without a lift model).
pub fn csv(cases: &[EnvelopeCase]) -> String {
    let field = |t: &str| {
        if t.contains([',', '"', '\n']) {
            format!("\"{}\"", t.replace('"', "\"\""))
        } else {
            t.to_string()
        }
    };
    let mut out = String::from(
        "label,point,altitude_m,eas_mps,tas_mps,mach,q_pa,load_factor,cl_required,alpha_deg\n",
    );
    let opt = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.5}"));
    for c in cases {
        out.push_str(&format!(
            "{},{},{},{},{:.4},{:.5},{:.3},{},{},{}\n",
            field(&c.label),
            field(&c.point),
            c.altitude_m,
            c.eas_mps,
            c.tas_mps,
            c.mach,
            c.q_pa,
            c.load_factor,
            opt(c.cl_required),
            opt(c.alpha_deg)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope() -> Envelope {
        Envelope {
            v_a_mps: 90.0,
            v_c_mps: 130.0,
            v_d_mps: 160.0,
            n_max: 2.5,
            n_min: -1.0,
            // One gust speed gives 2 corners, so 4 manoeuvre + 2 gust = 6 corner points.
            gust: vec![GustPoint {
                name: "C".into(),
                eas_mps: 130.0,
                delta_n: 0.8,
            }],
            altitudes_m: vec![0.0, 9000.0],
            lift: None,
        }
    }

    /// FAA-10: an envelope with 6 corner points at 2 altitudes makes 12 cases, each with its
    /// envelope point label and flow condition.
    #[test]
    fn test_faa_10_six_corner_points_at_two_altitudes_make_twelve_cases() {
        let cases = cases(&envelope()).unwrap();
        assert_eq!(cases.len(), 12);
        assert!(cases.iter().all(|c| !c.label.is_empty()));
        let labels: std::collections::BTreeSet<_> = cases.iter().map(|c| &c.label).collect();
        assert_eq!(labels.len(), 12, "every label is its own");
        let a_sea = &cases[0];
        assert_eq!(a_sea.label, "A at 0 m, n = 2.5");
        assert_eq!(a_sea.point, "A");
        // At sea level the true airspeed is the equivalent airspeed; Mach = 90 / 340.294.
        assert!((a_sea.tas_mps - 90.0).abs() < 1e-9);
        assert!((a_sea.mach - 90.0 / 340.294).abs() < 1e-4, "{}", a_sea.mach);
        // The gust corners: n = 1 +/- 0.8.
        let find = |l: &str| cases.iter().find(|c| c.label.starts_with(l)).unwrap();
        assert!((find("Gust C+ at 0").load_factor - 1.8).abs() < 1e-12);
        assert!((find("Gust C- at 0").load_factor - 0.2).abs() < 1e-12);
        assert_eq!(find("E at 0").load_factor, 0.0);
    }

    /// FAA-10: the flow condition equals a hand calculation: at 9,000 m (ISA density 0.46706
    /// kg/m3, speed of sound 303.0 m/s) an EAS of 160 m/s is a TAS of
    /// 160 sqrt(1.225 / 0.46706) = 259.1 m/s, Mach 0.855, and the dynamic pressure stays
    /// 0.5 * 1.225 * 160^2 = 15,680 Pa.
    #[test]
    fn test_faa_10_flow_condition_matches_a_hand_calculation() {
        let cases = cases(&envelope()).unwrap();
        let d = cases
            .iter()
            .find(|c| c.label.starts_with("D at 9000"))
            .unwrap();
        assert!((d.tas_mps - 259.1).abs() < 0.5, "{}", d.tas_mps);
        assert!((d.mach - 0.855).abs() < 0.003, "{}", d.mach);
        assert!((d.q_pa - 15_680.0).abs() < 1.0, "{}", d.q_pa);
        assert!(csv(&cases).starts_with("label,point,altitude_m,eas_mps,tas_mps,mach"));
    }

    /// FAA-10: with a lift model each case has the lift coefficient and angle its load factor
    /// needs: at 0 m, EAS 90 m/s, q = 4,961 Pa; W/S = 3,000 Pa and n = 2.5 give CL = 1.512 and
    /// with a slope of 0.1 per degree alpha = 15.1 degrees; the same flow at E (n = 0) is 0.
    #[test]
    fn test_faa_10_lift_model_gives_the_angle_of_each_load_factor() {
        let mut e = envelope();
        e.lift = Some(LiftModel {
            wing_loading_pa: 3000.0,
            cl_alpha_per_deg: 0.1,
            alpha_zero_lift_deg: 0.0,
        });
        let cases = cases(&e).unwrap();
        let a = &cases[0];
        assert!(
            (a.cl_required.unwrap() - 1.5117).abs() < 1e-3,
            "{:?}",
            a.cl_required
        );
        assert!((a.alpha_deg.unwrap() - 15.117).abs() < 0.02);
        let d = cases
            .iter()
            .find(|c| c.label.starts_with("D at 0"))
            .unwrap();
        let e0 = cases
            .iter()
            .find(|c| c.label.starts_with("E at 0"))
            .unwrap();
        // D and E fly the same speed and altitude at different load factors, so alpha differs.
        assert_eq!(d.tas_mps, e0.tas_mps);
        assert!(d.alpha_deg.unwrap() > 1.0 && e0.alpha_deg.unwrap().abs() < 1e-12);
        e.lift.as_mut().unwrap().wing_loading_pa = 0.0;
        assert!(super::cases(&e).unwrap_err().contains("wing loading"));
    }

    /// FAA-10: a bad entry names the problem and the fix.
    #[test]
    fn test_faa_10_errors_name_the_problem_and_the_fix() {
        let mut e = envelope();
        e.v_d_mps = 100.0;
        assert!(cases(&e).unwrap_err().contains("V_D is the highest"));
        let mut e = envelope();
        e.n_max = 0.5;
        assert!(cases(&e).unwrap_err().contains("above 1"));
        let mut e = envelope();
        e.altitudes_m = vec![0.0, 0.0];
        assert!(cases(&e).unwrap_err().contains("listed twice"));
        let mut e = envelope();
        e.altitudes_m = vec![-1.0e6];
        assert!(cases(&e).unwrap_err().contains("Altitude must be between"));
        let mut e = envelope();
        e.altitudes_m.clear();
        assert!(cases(&e).unwrap_err().contains("at least one altitude"));
    }
}
