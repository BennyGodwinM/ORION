//! MIL-08: static stability and control derivatives from a study over angle of attack, sideslip
//! or a control deflection.
//!
//! Each case's force-coefficient row is read as the wind-axis coefficients `forceCoeffs` writes
//! for the case's own `dragDir`, `liftDir` and `pitchAxis` (the study binds them to the inflow,
//! `study::bindings::WindAxes`): force `(Cd, Cs, Cl)` along the drag (x), side (y) and lift (z)
//! directions, and moments `(CmRoll, CmPitch, CmYaw)` about those same three axes. Every case
//! is turned into the case's own x, y, z (the body axes of `post_processing::axis_systems`) by
//! its alpha and beta, then into the axis system asked for, which is fixed at the reference
//! angles `alpha0`, `beta0` (the stability axes of a flight condition do not move with the sweep).
//! The derivative is the least-squares slope of the coefficient against the swept parameter over
//! the cases that share every other varied parameter.
//!
//! Sign convention (stated in every export): forces are positive along the axis they are named
//! for, moments follow the right-hand rule about it; alpha is positive for inflow with a +z
//! component and beta for inflow with a +y component, so wind x lies along
//! `(cos a cos b, sin b, sin a cos b)`; the case's own axes are x downstream along the chord at
//! zero angles, y span, z up.

use post_processing::axis_systems::{from_body, to_body, AxisSystem};

use crate::study_results::StudyResults;

/// The coefficient columns the wind-axis rows come from.
// not-ui-text: coefficient column and derivative names
const DRAG: &str = "Cd";
// not-ui-text: coefficient column and derivative names
const SIDE: &str = "Cs";
// not-ui-text: coefficient column and derivative names
const LIFT: &str = "Cl";
const ROLL: &str = "CmRoll";
// not-ui-text: coefficient column and derivative names
const PITCH: [&str; 2] = ["CmPitch", "Cm"];
const YAW: &str = "CmYaw";

/// Where the sweep and the reference angles come from.
#[derive(Clone, Debug, PartialEq)]
pub struct DerivativeRequest {
    /// The swept parameter (`alpha`, `beta`, or a control surface's name).
    pub sweep: String,
    /// The study parameters that hold each case's alpha and beta (degrees); a case without one
    /// has 0.
    pub alpha_param: String,
    pub beta_param: String,
    /// The reference condition the stability and wind axes are fixed at, degrees.
    pub alpha0_deg: f64,
    pub beta0_deg: f64,
    pub axes: Vec<AxisSystem>,
}

/// One derivative: the slope of a coefficient against the sweep, in two units.
#[derive(Clone, Debug, PartialEq)]
pub struct Derivative {
    pub axes: AxisSystem,
    /// `CZ_alpha`, `Cm_alpha`, ...
    pub name: String,
    /// What the coefficient is.
    pub meaning: String,
    pub per_deg: f64,
    pub per_rad: f64,
    pub points: usize,
    /// The largest distance of a point from the fitted line, in coefficient units.
    pub max_residual: f64,
}

/// The derivatives of one group of cases (the same values of every other varied parameter).
#[derive(Clone, Debug, PartialEq)]
pub struct DerivativeGroup {
    /// `all cases`, or `flap = 20`.
    pub name: String,
    pub derivatives: Vec<Derivative>,
}

/// Least-squares slope of `y` against `x`: slope, and the largest residual. `None` with fewer
/// than two distinct `x`.
pub fn linear_fit(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if points.len() < 2 || sxx <= 0.0 {
        return None;
    }
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx;
    let residual = points
        .iter()
        .map(|p| (p.1 - (my + slope * (p.0 - mx))).abs())
        .fold(0.0, f64::max);
    Some((slope, residual))
}

fn axes_label(axes: AxisSystem) -> &'static str {
    match axes {
        AxisSystem::Body => "body",
        AxisSystem::Stability => "stability",
        AxisSystem::Wind => "wind",
    }
}

/// The six coefficients of one case in `axes` fixed at the reference condition: `[CX, CY, CZ,
/// Cl, Cm, Cn]`. `None` when a needed column is missing (`Err` names it).
fn case_vector(
    c: &crate::study_results::Coefficients,
    alpha: f64,
    beta: f64,
    request: &DerivativeRequest,
    axes: AxisSystem,
) -> Result<[f64; 6], String> {
    let need = |name: &str| {
        c.get(name).ok_or_else(|| {
            ui_text::tr!(
                "stability_derivatives.the_coefficient_file_has_no_column",
                name = name
            )
        })
    };
    let pitch = PITCH.iter().find_map(|n| c.get(n)).ok_or_else(|| {
        ui_text::tr!(
            "stability_derivatives.the_coefficient_file_has_no_column_2",
            value = PITCH[0]
        )
    })?;
    let force_wind = [need(DRAG)?, need(SIDE)?, need(LIFT)?];
    let moment_wind = [need(ROLL)?, pitch, need(YAW)?];
    let turn = |v: [f64; 3]| {
        let body = to_body(AxisSystem::Wind, alpha, beta, v);
        from_body(axes, request.alpha0_deg, request.beta0_deg, body)
    };
    let (f, m) = (turn(force_wind), turn(moment_wind));
    Ok([f[0], f[1], f[2], m[0], m[1], m[2]])
}

/// The derivatives of every coefficient with respect to the swept parameter, per group of
/// cases, in each axis system asked for.
pub fn derivatives(
    results: &StudyResults,
    request: &DerivativeRequest,
) -> Result<Vec<DerivativeGroup>, String> {
    if !results.parameter_names.contains(&request.sweep) {
        return Err(ui_text::tr!(
            "stability_derivatives.the_study_has_no_parameter_named",
            sweep = request.sweep,
            parameter_names = results.parameter_names.join(", ")
        ));
    }
    let others: Vec<String> = results
        .varied_parameters()
        .into_iter()
        .filter(|p| *p != request.sweep)
        .collect();
    let mut out = Vec::new();
    // Group the cases with results by the values of the other varied parameters.
    let mut names: Vec<String> = Vec::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    for (i, case) in results.cases.iter().enumerate() {
        let (Ok(_), Some(_)) = (&case.outcome, case.parameters.get(&request.sweep)) else {
            continue;
        };
        let name = if others.is_empty() {
            ui_text::tr!("stability_derivatives.all_cases").to_string()
        } else {
            others
                .iter()
                .map(|p| {
                    let v = case
                        .parameters
                        .get(p)
                        .map_or("?".to_string(), |v| study::parameters::format_number(*v));
                    format!("{p} = {v}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        match names.iter().position(|n| *n == name) {
            Some(g) => members[g].push(i),
            None => {
                names.push(name);
                members.push(vec![i]);
            }
        }
    }
    if names.is_empty() {
        return Err(ui_text::tr!(
            "stability_derivatives.no_case_with_results_has_run",
            sweep = request.sweep
        ));
    }
    for (name, cases) in names.into_iter().zip(members) {
        let mut derivatives = Vec::new();
        for &axes in &request.axes {
            let mut columns: Vec<Vec<(f64, f64)>> = vec![Vec::new(); 6];
            for &i in &cases {
                let case = &results.cases[i];
                let Ok(c) = &case.outcome else { continue };
                let angle = |p: &str| case.parameters.get(p).copied().unwrap_or(0.0);
                let v = case_vector(
                    c,
                    angle(&request.alpha_param),
                    angle(&request.beta_param),
                    request,
                    axes,
                )
                .map_err(|e| format!("{}: {e}", case.folder))?;
                let x = case.parameters[&request.sweep];
                for (col, value) in columns.iter_mut().zip(v) {
                    col.push((x, value));
                }
            }
            let coefficients = [
                ("CX", ui_text::tr!("stability_derivatives.force_along_x")),
                (
                    "CY",
                    ui_text::tr!("stability_derivatives.side_force_along_y"),
                ),
                ("CZ", ui_text::tr!("stability_derivatives.force_along_z")),
                // not-ui-text: coefficient column and derivative names
                ("Cl", "rolling moment about x"),
                // not-ui-text: coefficient column and derivative names
                ("Cm", "pitching moment about y"),
                // not-ui-text: coefficient column and derivative names
                ("Cn", "yawing moment about z"),
            ];
            for (col, (coef, meaning)) in columns.iter().zip(coefficients) {
                let Some((slope, residual)) = linear_fit(col) else {
                    return Err(ui_text::tr!(
                        "stability_derivatives.fewer_than_two_different_values_have",
                        name = name,
                        sweep = request.sweep
                    ));
                };
                let mut push = |coef: &str, meaning: &str| {
                    derivatives.push(Derivative {
                        axes,
                        name: format!("{coef}_{}", request.sweep),
                        meaning: meaning.to_string(),
                        per_deg: slope,
                        per_rad: slope * 180.0 / std::f64::consts::PI,
                        points: col.len(),
                        max_residual: residual,
                    })
                };
                push(coef, meaning);
                // In the stability and wind axes the z axis is the lift direction.
                if coef == "CZ" && axes != AxisSystem::Body {
                    push(
                        "CL",
                        ui_text::tr!("stability_derivatives.lift_coefficient_force_along_the_lift"),
                    );
                }
            }
        }
        out.push(DerivativeGroup { name, derivatives });
    }
    Ok(out)
}

// not-ui-text-block: CSV export
/// The export: `#` comment lines with the sign convention, axes and references, then
/// `group,axes,derivative,meaning,per_deg,per_rad,points,max_residual`.
pub fn csv(
    groups: &[DerivativeGroup],
    request: &DerivativeRequest,
    references: Option<(f64, f64, [f64; 3])>,
) -> String {
    let mut out = String::new();
    out.push_str("# ORION static stability and control derivatives\n");
    out.push_str(&format!(
        "# swept parameter: {}; alpha from {}, beta from {} (degrees)\n",
        request.sweep, request.alpha_param, request.beta_param
    ));
    out.push_str(&format!(
        "# axis systems: {}; stability and wind axes fixed at alpha0 = {} deg, beta0 = {} deg\n",
        request
            .axes
            .iter()
            .map(|a| axes_label(*a))
            .collect::<Vec<_>>()
            .join(", "),
        request.alpha0_deg,
        request.beta0_deg
    ));
    out.push_str(
        "# sign convention: forces positive along the axis named, moments by the right-hand \
         rule about it; alpha positive for inflow with a +z component, beta for a +y \
         component; case axes x downstream along the chord, y span, z up; stability z and wind \
         z are the lift direction\n",
    );
    match references {
        Some((area, length, centre)) => out.push_str(&format!(
            "# reference values: area {area} m2, length {length} m, moment reference point \
             ({}, {}, {}) m\n",
            centre[0], centre[1], centre[2]
        )),
        None => out.push_str(
            "# reference values: not found in the study's case folders (forceCoeffs1 Aref, lRef \
             and CofR); coefficients are as written by the solver\n",
        ),
    }
    out.push_str("group,axes,derivative,meaning,per_deg,per_rad,points,max_residual\n");
    for g in groups {
        for d in &g.derivatives {
            out.push_str(&format!(
                "{},{},{},{},{:e},{:e},{},{:e}\n",
                crate::study_results::csv_field(&g.name),
                axes_label(d.axes),
                d.name,
                crate::study_results::csv_field(&d.meaning),
                d.per_deg,
                d.per_rad,
                d.points,
                d.max_residual
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study_results::{CaseResult, Coefficients};
    use std::collections::BTreeMap;

    /// A study whose body-axis coefficients are linear in alpha and beta, written the way
    /// `forceCoeffs` would write them: wind-axis columns for each case's own angles.
    fn synthetic(cases: &[(f64, f64)]) -> StudyResults {
        let body = |a: f64, b: f64| {
            (
                [0.02 + 0.01 * a, 0.003 * b, 0.2 + 0.1 * a],
                [-0.0007 * b, -0.01 * a, 0.0008 * b],
            )
        };
        let mut results = StudyResults {
            parameter_names: vec!["alpha".into(), "beta".into()],
            ..Default::default()
        };
        for (i, &(a, b)) in cases.iter().enumerate() {
            let (f, m) = body(a, b);
            let f = from_body(AxisSystem::Wind, a, b, f);
            let m = from_body(AxisSystem::Wind, a, b, m);
            let values = [
                ("Cd", f[0]),
                ("Cs", f[1]),
                ("Cl", f[2]),
                ("CmRoll", m[0]),
                ("CmPitch", m[1]),
                ("CmYaw", m[2]),
            ]
            .map(|(n, v)| (n.to_string(), v.to_string(), v));
            results.cases.push(CaseResult {
                folder: format!("case-{:03}", i + 1),
                label: format!("alpha = {a}, beta = {b}"),
                parameters: BTreeMap::from([("alpha".into(), a), ("beta".into(), b)]),
                outcome: Ok(Coefficients {
                    file_name: "coefficient.dat".into(),
                    time: "100".into(),
                    values: values.to_vec(),
                }),
                case_setup: None,
            });
        }
        results
    }

    fn request(sweep: &str, axes: &[AxisSystem], alpha0: f64) -> DerivativeRequest {
        DerivativeRequest {
            sweep: sweep.into(),
            alpha_param: "alpha".into(),
            beta_param: "beta".into(),
            alpha0_deg: alpha0,
            beta0_deg: 0.0,
            axes: axes.to_vec(),
        }
    }

    fn value(groups: &[DerivativeGroup], axes: AxisSystem, name: &str) -> f64 {
        groups[0]
            .derivatives
            .iter()
            .find(|d| d.axes == axes && d.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .per_deg
    }

    /// MIL-08: for a synthetic study with known linear coefficients, each derivative equals the
    /// known value (1 percent allowed; the arithmetic is exact to rounding).
    #[test]
    fn test_mil_08_known_linear_coefficients_give_the_known_derivatives() {
        let alpha_sweep =
            synthetic(&[(-4.0, 0.0), (-2.0, 0.0), (0.0, 0.0), (2.0, 0.0), (4.0, 0.0)]);
        let g = derivatives(
            &alpha_sweep,
            &request("alpha", &[AxisSystem::Body, AxisSystem::Stability], 0.0),
        )
        .unwrap();
        for axes in [AxisSystem::Body, AxisSystem::Stability] {
            assert!((value(&g, axes, "CZ_alpha") - 0.1).abs() < 1e-9, "{axes:?}");
            assert!((value(&g, axes, "Cm_alpha") + 0.01).abs() < 1e-9);
            assert!((value(&g, axes, "CX_alpha") - 0.01).abs() < 1e-9);
        }
        assert!((value(&g, AxisSystem::Stability, "CL_alpha") - 0.1).abs() < 1e-9);
        let beta_sweep = synthetic(&[(0.0, -4.0), (0.0, -2.0), (0.0, 0.0), (0.0, 2.0), (0.0, 4.0)]);
        let g = derivatives(
            &beta_sweep,
            &request("beta", &[AxisSystem::Body, AxisSystem::Stability], 0.0),
        )
        .unwrap();
        for axes in [AxisSystem::Body, AxisSystem::Stability] {
            assert!((value(&g, axes, "CY_beta") - 0.003).abs() < 1e-9);
            assert!((value(&g, axes, "Cl_beta") + 0.0007).abs() < 1e-9);
            assert!((value(&g, axes, "Cn_beta") - 0.0008).abs() < 1e-9);
        }
        let d = &g[0].derivatives[0];
        assert!((d.per_rad - d.per_deg * 180.0 / std::f64::consts::PI).abs() < 1e-12);
        assert!(d.max_residual < 1e-12 && d.points == 5);
    }

    /// The stability axes are fixed at alpha0: the body derivatives turned by alpha0 about y
    /// (hand calculation with sine and cosine).
    #[test]
    fn test_mil_08_stability_axes_are_fixed_at_the_reference_alpha() {
        let sweep = synthetic(&[(-2.0, 0.0), (0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (6.0, 0.0)]);
        let g = derivatives(&sweep, &request("alpha", &[AxisSystem::Stability], 3.0)).unwrap();
        let a0 = 3f64.to_radians();
        // Body slopes (0.01, 0, 0.1): x_s = x cos a0 + z sin a0; z_s = -x sin a0 + z cos a0.
        let cx = 0.01 * a0.cos() + 0.1 * a0.sin();
        let cz = -0.01 * a0.sin() + 0.1 * a0.cos();
        assert!((value(&g, AxisSystem::Stability, "CX_alpha") - cx).abs() < 1e-9);
        assert!((value(&g, AxisSystem::Stability, "CZ_alpha") - cz).abs() < 1e-9);
    }

    #[test]
    fn test_mil_08_errors_name_the_problem_and_the_fix() {
        let one = synthetic(&[(0.0, 0.0)]);
        let e = derivatives(&one, &request("alpha", &[AxisSystem::Body], 0.0)).unwrap_err();
        assert!(
            e.contains("fewer than two") && e.contains("Run more cases"),
            "{e}"
        );
        let e = derivatives(&one, &request("flap", &[AxisSystem::Body], 0.0)).unwrap_err();
        assert!(
            e.contains("no parameter named flap") && e.contains("Choose one of"),
            "{e}"
        );
    }

    #[test]
    fn test_mil_08_export_states_axes_sign_convention_and_references() {
        let sweep = synthetic(&[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0)]);
        let req = request("alpha", &[AxisSystem::Stability, AxisSystem::Body], 0.0);
        let g = derivatives(&sweep, &req).unwrap();
        let text = csv(&g, &req, Some((2.0, 1.0, [0.25, 0.0, 0.0])));
        assert!(text.contains("axis systems: stability, body"));
        assert!(text.contains("sign convention"));
        assert!(text.contains(
            "reference values: area 2 m2, length 1 m, moment reference point (0.25, 0, 0) m"
        ));
        assert!(text.contains("all cases,stability,CL_alpha"));
        assert!(text.contains("all cases,body,CZ_alpha"));
    }

    /// `orion study-derivatives` on a study folder with force-coefficient files: writes the
    /// export with its header, and a missing sweep parameter is refused without writing.
    #[test]
    fn test_mil_08_cli_writes_the_export_from_a_study_folder() {
        let dir = crate::study_results::TestDir::new();
        let study = dir.path().join("t.study");
        for (i, a) in [0.0, 2.0, 4.0].into_iter().enumerate() {
            let case = study.join(format!("case-{:03}", i + 1));
            let out = case.join("postProcessing/c/0");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(
                case.join("study_case.json"),
                format!("{{\"label\":\"alpha = {a}\",\"parameters\":{{\"alpha\":{a}}}}}"),
            )
            .unwrap();
            let cl = 0.2 + 0.1 * a;
            std::fs::write(
                out.join("coefficient.dat"),
                format!(
                    "# Time\tCd\tCs\tCl\tCmRoll\tCmPitch\tCmYaw\n1\t0.02\t0\t{cl}\t0\t-0.01\t0\n"
                ),
            )
            .unwrap();
        }
        let out = dir.path().join("deriv.csv");
        let code = crate::cli::study_derivatives(
            &study,
            &out,
            "alpha",
            "alpha",
            "beta",
            0.0,
            0.0,
            &["stability".to_string()],
        );
        assert_eq!(code, crate::cli::EXIT_SUCCESS);
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("# sign convention"));
        assert!(text.contains("all cases,stability,CL_alpha"));
        let missing = dir.path().join("none.csv");
        let code = crate::cli::study_derivatives(
            &study,
            &missing,
            "flap",
            "alpha",
            "beta",
            0.0,
            0.0,
            &["body".to_string()],
        );
        assert_eq!(code, crate::cli::EXIT_OPERATIONAL_FAILURE);
        assert!(!missing.exists());
    }
}
