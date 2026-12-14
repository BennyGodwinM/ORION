//! ORN-C-005: the CFD drag polar ORION sends to AVIDES.
//!
//! One finished case gives one polar point: the mean CL, CD and Cm of the last
//! [`SETTLE_WINDOW`] samples of its `forceCoeffs` output, in wind axes, at the angle of attack
//! read from the case's own freestream (`0/U`). A set of points is fitted the way AVIDES fits
//! its SU2 polar (`acd-tools/src/tools/su2.rs`, `fit_polar`): CL linear in alpha, and
//! CD = cd0 + k1 (CL - cl0)^2, with cd0 the minimum drag. The format of the three files written
//! from it (`polar.csv`, `polar.json`, `aero_cfd.toml`) is documented in
//! `docs/contracts/polar-format.md`.

use std::path::Path;

use crate::convergence::spread_percent;
use crate::export_provenance::{OpenFoamIdentity, SourceFile};
use crate::force_coeffs::{find_force_coeffs_file, read_force_coeffs_samples, ForceCoeffSample};

/// The number of final `forceCoeffs` samples averaged into a point and checked for settling.
pub const SETTLE_WINDOW: usize = 50;
/// A coefficient has settled when its range over the window is within this many percent of
/// its mean, or within its absolute floor below, whichever is larger.
pub const SETTLE_RELATIVE_PERCENT: f64 = 0.5;
/// Absolute settling floor for CL (and Cm): 0.002.
pub const SETTLE_CL_ABS: f64 = 0.002;
/// Absolute settling floor for CD: 0.0002 (two drag counts).
pub const SETTLE_CD_ABS: f64 = 0.0002;

/// The schema name and version written into `polar.json`.
pub const SCHEMA: &str = "orion-polar";
pub const SCHEMA_VERSION: &str = "1.1";

/// The force references a case's `forceCoeffs` object was written with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaseReferences {
    pub a_ref_m2: f64,
    pub l_ref_m: f64,
    pub mag_u_inf_mps: f64,
    pub rho_inf: f64,
    pub cof_r_m: [f64; 3],
    pub drag_dir: [f64; 3],
    pub lift_dir: [f64; 3],
}

/// One case's point on the polar (wind-axis coefficients).
#[derive(Clone, Debug, PartialEq)]
pub struct PolarPoint {
    /// The case folder's name.
    pub case: String,
    pub alpha_deg: f64,
    pub beta_deg: f64,
    pub speed_mps: f64,
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
    /// The last iteration (time) in the coefficient file.
    pub last_iteration: u32,
    /// How many samples were averaged (the window, or fewer when the run was shorter).
    pub samples_averaged: usize,
    /// CL and CD both settled over a full window.
    pub converged: bool,
    pub references: CaseReferences,
    /// The OpenFOAM version named in the case's solver log header, when there is one.
    pub openfoam_version: Option<String>,
    /// MIL-03: SHA-256 of the case's input files (`post_processing::provenance`).
    pub inputs_sha256: Option<String>,
    /// ORN-C-011: SHA-256 of each file the point was read from (coefficients, references,
    /// freestream), by case-relative path.
    pub source_files: Vec<SourceFile>,
}

/// MIL-03: who made the export (written into every polar file).
#[derive(Clone, Copy, Debug)]
pub struct Producer<'a> {
    pub orion_version: &'a str,
    pub build_id: &'a str,
    pub wsl_distribution: Option<&'a str>,
    pub created_utc: &'a str,
}

/// The fit AVIDES uses: CD = cd0 + k1 (CL - cl0)^2 and CL = cl0 + a alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolarFit {
    pub cd0: f64,
    pub k1: f64,
    pub cl_alpha_per_deg: f64,
    /// CL at alpha = 0.
    pub cl0: f64,
}

/// A polar: the points sorted by angle of attack, and their fit when there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Polar {
    pub points: Vec<PolarPoint>,
    pub fit: Option<PolarFit>,
    /// Things the reader should know (cases that disagree on references, unsettled points).
    pub warnings: Vec<String>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `( a b c )` → `[a, b, c]`.
pub(crate) fn parse_vector(text: &str) -> Option<[f64; 3]> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let v: Vec<f64> = inner
        .split_whitespace()
        .map(|t| t.parse().ok())
        .collect::<Option<_>>()?;
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

/// The value text of the first `key value;` line in `body`, without the `;`.
pub(crate) fn entry<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    body.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(key)?;
        if !rest.starts_with([' ', '\t']) {
            return None;
        }
        Some(rest.trim().trim_end_matches(';').trim())
    })
}

/// The freestream velocity: `0/U`'s `internalField uniform (x y z);`.
pub fn read_freestream(case_dir: &Path) -> Result<[f64; 3], String> {
    let text = std::fs::read_to_string(case_dir.join("0").join("U")).map_err(|e| {
        format!("could not read 0/U ({e}); export the polar from a case folder ORION set up")
    })?;
    let value = entry(&text, "internalField")
        .and_then(|v| v.strip_prefix("uniform"))
        .and_then(parse_vector)
        .ok_or_else(|| {
            "0/U has no 'internalField uniform (x y z)' freestream; set the inflow in Case Setup \
             and write the case again"
                .to_string()
        })?;
    if norm(value) <= 0.0 || !value.iter().all(|c| c.is_finite()) {
        return Err("0/U's freestream velocity is zero; set a non-zero inflow speed".into());
    }
    Ok(value)
}

/// The `forceCoeffs` object's references from `system/controlDict` (ORION writes it as
/// `forceCoeffs1`; another `type forceCoeffs;` entry is used when that one is missing).
pub fn read_references(case_dir: &Path) -> Result<CaseReferences, String> {
    let text = std::fs::read_to_string(case_dir.join("system").join("controlDict"))
        .map_err(|e| format!("could not read system/controlDict ({e}); is this a case folder?"))?;
    let names = case_writer::functions_entry_names(&text);
    let body = names
        .iter()
        .filter_map(|n| case_writer::functions_entry_body(&text, n))
        .find(|b| entry(b, "type") == Some("forceCoeffs"))
        .ok_or_else(|| {
            "system/controlDict has no forceCoeffs function object; turn on force coefficients \
             in Case Setup (reference area and length) and run the case again"
                .to_string()
        })?;
    let num = |key: &str| -> Result<f64, String> {
        entry(body, key)
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| format!("the forceCoeffs object has no numeric '{key}'"))
    };
    let vec = |key: &str| -> Result<[f64; 3], String> {
        entry(body, key)
            .and_then(parse_vector)
            .ok_or_else(|| format!("the forceCoeffs object has no '{key} (x y z)'"))
    };
    Ok(CaseReferences {
        a_ref_m2: num("Aref")?,
        l_ref_m: num("lRef")?,
        mag_u_inf_mps: num("magUInf")?,
        rho_inf: entry(body, "rhoInf")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0),
        cof_r_m: vec("CofR")?,
        drag_dir: vec("dragDir")?,
        lift_dir: vec("liftDir")?,
    })
}

/// Resolves body-direction coefficients (`cd` along `drag_dir`, `cl` along `lift_dir`) into
/// wind axes for the freestream direction `u`: drag along `u`, lift perpendicular to `u` in the
/// lift-drag plane. Errors when the freestream is not in that plane (sideslip).
pub fn wind_axis_coefficients(
    cd: f64,
    cl: f64,
    drag_dir: [f64; 3],
    lift_dir: [f64; 3],
    u: [f64; 3],
) -> Result<(f64, f64), String> {
    let (nd, nl, nu) = (norm(drag_dir), norm(lift_dir), norm(u));
    if nd <= 0.0 || nl <= 0.0 || nu <= 0.0 {
        return Err("dragDir, liftDir and the freestream must be non-zero".into());
    }
    let (d, l, u) = (
        scale(drag_dir, 1.0 / nd),
        scale(lift_dir, 1.0 / nl),
        scale(u, 1.0 / nu),
    );
    if dot(d, l).abs() > 1e-6 {
        return Err("dragDir and liftDir are not perpendicular".into());
    }
    // Component of u out of the lift-drag plane.
    let in_plane = dot(u, d).powi(2) + dot(u, l).powi(2);
    if (1.0 - in_plane).abs() > 1e-6 {
        return Err(
            "the freestream is not in the lift-drag plane (sideslip); the polar export needs \
             zero sideslip"
                .into(),
        );
    }
    let force = [
        cd * d[0] + cl * l[0],
        cd * d[1] + cl * l[1],
        cd * d[2] + cl * l[2],
    ];
    let lift_wind = sub(l, scale(u, dot(l, u)));
    let lift_wind = scale(lift_wind, 1.0 / norm(lift_wind));
    Ok((dot(force, u), dot(force, lift_wind)))
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn settled(values: &[f64], abs_floor: f64) -> bool {
    let Some(_) = spread_percent(values) else {
        return false;
    };
    let max = values.iter().cloned().fold(f64::MIN, f64::max);
    let min = values.iter().cloned().fold(f64::MAX, f64::min);
    let m = mean(values).abs();
    (max - min) <= abs_floor.max(m * SETTLE_RELATIVE_PERCENT / 100.0)
}

/// ORN-C-008: whether the last `SETTLE_WINDOW` samples of CL and CD settled (the same check
/// `read_case_point` makes for a polar point's `converged`), on the coefficients as written.
pub fn coefficients_settled(samples: &[ForceCoeffSample]) -> bool {
    let tail = &samples[samples.len().saturating_sub(SETTLE_WINDOW)..];
    let cls: Vec<f64> = tail.iter().map(|s| s.cl).collect();
    let cds: Vec<f64> = tail.iter().map(|s| s.cd).collect();
    tail.len() == SETTLE_WINDOW && settled(&cls, SETTLE_CL_ABS) && settled(&cds, SETTLE_CD_ABS)
}

/// The polar point from one finished case.
pub fn read_case_point(case_dir: &Path) -> Result<PolarPoint, String> {
    let name = case_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "case".into());
    let refs = read_references(case_dir)?;
    let u = read_freestream(case_dir)?;
    let file = find_force_coeffs_file(case_dir).ok_or_else(|| {
        "no forceCoeffs output under postProcessing/; run the case to completion first".to_string()
    })?;
    let samples: Vec<ForceCoeffSample> = read_force_coeffs_samples(&file).unwrap_or_default();
    if samples.is_empty() {
        return Err("the forceCoeffs output has no data rows; run the case first".into());
    }
    let tail = &samples[samples.len().saturating_sub(SETTLE_WINDOW)..];
    let mut cls = Vec::with_capacity(tail.len());
    let mut cds = Vec::with_capacity(tail.len());
    for s in tail {
        let (cd, cl) = wind_axis_coefficients(s.cd, s.cl, refs.drag_dir, refs.lift_dir, u)?;
        cds.push(cd);
        cls.push(cl);
    }
    let cms: Vec<f64> = tail.iter().map(|s| s.cm).collect();
    let speed = norm(u);
    Ok(PolarPoint {
        case: name,
        alpha_deg: u[2].atan2(u[0]).to_degrees(),
        beta_deg: (u[1] / speed).asin().to_degrees(),
        speed_mps: speed,
        cl: mean(&cls),
        cd: mean(&cds),
        cm: mean(&cms),
        last_iteration: samples.last().map(|s| s.iteration).unwrap_or(0),
        samples_averaged: tail.len(),
        converged: tail.len() == SETTLE_WINDOW
            && settled(&cls, SETTLE_CL_ABS)
            && settled(&cds, SETTLE_CD_ABS),
        references: refs,
        openfoam_version: post_processing::provenance::openfoam_version_from_logs(case_dir),
        inputs_sha256: post_processing::provenance::case_inputs_sha256(case_dir).ok(),
        source_files: vec![
            SourceFile::read(case_dir, "coefficients", &file)?,
            SourceFile::read(
                case_dir,
                "references",
                &case_dir.join("system").join("controlDict"),
            )?,
            SourceFile::read(case_dir, "freestream", &case_dir.join("0").join("U"))?,
        ],
    })
}

fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for c in 0..3 {
        let piv = (c..3).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in 0..3 {
            if r != c {
                let f = a[r][c] / a[c][c];
                let pivot_row = a[c];
                for (x, p) in a[r].iter_mut().zip(pivot_row).skip(c) {
                    *x -= f * p;
                }
                b[r] -= f * b[c];
            }
        }
    }
    Some([b[0] / a[0][0], b[1] / a[1][1], b[2] / a[2][2]])
}

/// AVIDES's polar fit (`acd-tools` `su2::fit_polar`), reproduced so the numbers mean the same
/// thing on both sides. Two points give a polar symmetric about CL = 0; fewer give none, and a
/// fit whose CD does not curve upward with CL (k1 <= 0) is no polar.
pub fn fit_polar(points: &[PolarPoint]) -> Option<PolarFit> {
    match points.len() {
        0 | 1 => None,
        2 => {
            let (a, b) = (&points[0], &points[1]);
            let dcl = b.cl - a.cl;
            let dc2 = b.cl * b.cl - a.cl * a.cl;
            if dcl.abs() < 1e-9 || dc2.abs() < 1e-12 {
                return None;
            }
            let k1 = (b.cd - a.cd) / dc2;
            if k1 <= 0.0 {
                return None;
            }
            let cla = dcl / (b.alpha_deg - a.alpha_deg);
            Some(PolarFit {
                cd0: a.cd - k1 * a.cl * a.cl,
                k1,
                cl_alpha_per_deg: cla,
                cl0: a.cl - cla * a.alpha_deg,
            })
        }
        n => {
            let nf = n as f64;
            let sa: f64 = points.iter().map(|p| p.alpha_deg).sum();
            let sl: f64 = points.iter().map(|p| p.cl).sum();
            let saa: f64 = points.iter().map(|p| p.alpha_deg * p.alpha_deg).sum();
            let sal: f64 = points.iter().map(|p| p.alpha_deg * p.cl).sum();
            let den = nf * saa - sa * sa;
            if den.abs() < 1e-12 {
                return None;
            }
            let cla = (nf * sal - sa * sl) / den;
            let cl0 = (sl - cla * sa) / nf;
            let m = |f: &dyn Fn(&PolarPoint) -> f64| points.iter().map(f).sum::<f64>();
            let s1 = m(&|p| p.cl);
            let s2 = m(&|p| p.cl.powi(2));
            let s3 = m(&|p| p.cl.powi(3));
            let s4 = m(&|p| p.cl.powi(4));
            let t0 = m(&|p| p.cd);
            let t1 = m(&|p| p.cd * p.cl);
            let t2 = m(&|p| p.cd * p.cl * p.cl);
            let [a0, a1, a2] = solve3([[nf, s1, s2], [s1, s2, s3], [s2, s3, s4]], [t0, t1, t2])?;
            if a2 <= 0.0 {
                return None;
            }
            Some(PolarFit {
                cd0: a0 - a1 * a1 / (4.0 * a2),
                k1: a2,
                cl_alpha_per_deg: cla,
                cl0,
            })
        }
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Builds the polar from case points: sorts by alpha, fits, and lists warnings.
pub fn build_polar(mut points: Vec<PolarPoint>) -> Polar {
    points.sort_by(|a, b| a.alpha_deg.total_cmp(&b.alpha_deg));
    let mut warnings = Vec::new();
    if let Some(first) = points.first() {
        let r0 = first.references;
        for p in &points[1..] {
            let r = p.references;
            if !(close(r.a_ref_m2, r0.a_ref_m2)
                && close(r.l_ref_m, r0.l_ref_m)
                && (0..3).all(|i| close(r.cof_r_m[i], r0.cof_r_m[i])))
            {
                warnings.push(format!(
                    "case '{}' uses different reference area, length or moment centre from '{}'; \
                     its coefficients are not on the same basis",
                    p.case, first.case
                ));
            }
        }
    }
    for p in points.iter().filter(|p| !p.converged) {
        warnings.push(format!(
            "case '{}' has not settled (CL/CD still changing over its last {} samples); run it \
             longer before relying on it",
            p.case, SETTLE_WINDOW
        ));
    }
    let fit = fit_polar(&points);
    if fit.is_none() && points.len() >= 2 {
        warnings.push(
            "no drag polar could be fitted (CD does not rise with CL^2 over these cases); \
             aero_cfd.toml was not written"
                .into(),
        );
    } else if points.len() < 2 {
        warnings.push(
            "a polar fit needs at least two angles of attack; aero_cfd.toml was not written".into(),
        );
    }
    Polar {
        points,
        fit,
        warnings,
    }
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// `polar.csv`: `# ` comment lines with the configuration identity (MIL-03), a header row,
/// then one row per case in alpha order.
pub fn polar_csv(polar: &Polar, producer: &Producer) -> String {
    let openfoam = polar
        .points
        .iter()
        .find_map(|p| p.openfoam_version.as_deref())
        .map(|raw| {
            let id = OpenFoamIdentity::from_log_text(raw);
            format!("{} ({})", id.version, id.flavour)
        })
        .unwrap_or_else(|| "not recorded".into());
    let mut out = format!(
        "# ORION v{} (build {}), {}\n# OpenFOAM: {openfoam}\n# WSL2 distribution: {}\n\
         # case_inputs_sha256: SHA-256 of each case's 0/, constant/ and system/ files\n\
         # SHA-256 of each source file a point was read from: polar.json points[].source_files\n",
        producer.orion_version,
        producer.build_id,
        producer.created_utc,
        producer.wsl_distribution.unwrap_or("not recorded"),
    );
    out.push_str(
        "case,alpha_deg,beta_deg,speed_mps,CL,CD,Cm,last_iteration,samples_averaged,converged,case_inputs_sha256\n",
    );
    for p in &polar.points {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_field(&p.case),
            p.alpha_deg,
            p.beta_deg,
            p.speed_mps,
            p.cl,
            p.cd,
            p.cm,
            p.last_iteration,
            p.samples_averaged,
            p.converged,
            p.inputs_sha256.as_deref().unwrap_or("")
        ));
    }
    out
}

/// `polar.json`: schema `orion-polar` 1.0 (see `docs/contracts/polar-format.md`).
pub fn polar_json(polar: &Polar, producer: &Producer) -> String {
    let refs = polar.points.first().map(|p| {
        let r = p.references;
        serde_json::json!({
            "reference_area_m2": r.a_ref_m2,
            "reference_length_m": r.l_ref_m,
            "moment_centre_m": r.cof_r_m,
            "rho_inf_kg_m3": r.rho_inf,
            "speed_mps": r.mag_u_inf_mps,
        })
    });
    let identity = |p: &PolarPoint| {
        p.openfoam_version
            .as_deref()
            .map(OpenFoamIdentity::from_log_text)
    };
    let first = polar.points.iter().find_map(identity);
    let openfoam = first.as_ref().map(|id| id.version.clone());
    let flavour = first.as_ref().map(|id| id.flavour);
    let value = serde_json::json!({
        "schema": SCHEMA,
        "schema_version": SCHEMA_VERSION,
        "producer": {
            "tool": "ORION",
            "version": producer.orion_version,
            "build_id": producer.build_id,
            "openfoam_version": openfoam,
            "openfoam_flavour": flavour,
            "wsl_distribution": producer.wsl_distribution,
            "created_utc": producer.created_utc,
        },
        "axes": "wind",
        "coefficient_basis": "mean of the last forceCoeffs samples (see samples_averaged)",
        "settle_window": SETTLE_WINDOW,
        "converged": !polar.points.is_empty() && polar.points.iter().all(|p| p.converged),
        "references": refs,
        "points": polar.points.iter().map(|p| serde_json::json!({
            "case": p.case,
            "alpha_deg": p.alpha_deg,
            "beta_deg": p.beta_deg,
            "speed_mps": p.speed_mps,
            "CL": p.cl,
            "CD": p.cd,
            "Cm": p.cm,
            "last_iteration": p.last_iteration,
            "samples_averaged": p.samples_averaged,
            "converged": p.converged,
            "case_inputs_sha256": p.inputs_sha256,
            "openfoam_version": identity(p).map(|id| id.version),
            "openfoam_flavour": identity(p).map(|id| id.flavour),
            "source_files": p.source_files.iter().map(SourceFile::to_json).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "fit": polar.fit.map(|f| serde_json::json!({
            "model": "CD = cd0 + k1 (CL - cl0_drag)^2, CL = cl0 + cl_alpha_per_deg * alpha_deg",
            "cd0": f.cd0,
            "k1": f.k1,
            "cl_alpha_per_deg": f.cl_alpha_per_deg,
            "cl0": f.cl0,
        })),
        "warnings": polar.warnings,
    });
    let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
    text.push('\n');
    text
}

/// The range AVIDES accepts for `[aero_cfd]` (`acd-core` `AeroCfd::validate`).
pub fn avides_accepts(fit: &PolarFit) -> bool {
    fit.cd0 > 0.0 && fit.cd0 < 1.0 && fit.k1 > 0.0 && fit.k1 < 2.0
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `aero_cfd.toml`: the `[aero_cfd]` table AVIDES reads into its project file, or `None` when
/// there is no fit or AVIDES would refuse it.
pub fn aero_cfd_toml(polar: &Polar, producer: &Producer) -> Option<String> {
    let (orion_version, created_utc) = (producer.orion_version, producer.created_utc);
    let fit = polar.fit.filter(avides_accepts)?;
    let (lo, hi) = (
        polar.points.first()?.alpha_deg,
        polar.points.last()?.alpha_deg,
    );
    let unsettled = polar.points.iter().filter(|p| !p.converged).count();
    let mut source = format!(
        "ORION v{orion_version} CFD polar, {} cases, alpha {lo:.2} to {hi:.2} deg, {created_utc}",
        polar.points.len()
    );
    if unsettled > 0 {
        source.push_str(&format!(", {unsettled} not settled"));
    }
    Some(format!(
        "# Written by ORION v{orion_version} (build {build}). Paste into the AVIDES project file (or merge this table)\n\
         # to size with this CFD polar. Full polar: polar.json / polar.csv next to this file.\n\
         [aero_cfd]\n\
         cd0 = {:.6}\n\
         k1 = {:.6}\n\
         cl_alpha_per_deg = {:.6}\n\
         source = {}\n",
        fit.cd0,
        fit.k1,
        fit.cl_alpha_per_deg,
        toml_string(&source),
        build = producer.build_id,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(alpha: f64, cl: f64, cd: f64) -> PolarPoint {
        PolarPoint {
            case: format!("a{alpha}"),
            alpha_deg: alpha,
            beta_deg: 0.0,
            speed_mps: 50.0,
            cl,
            cd,
            cm: 0.0,
            last_iteration: 1000,
            samples_averaged: SETTLE_WINDOW,
            converged: true,
            references: CaseReferences {
                a_ref_m2: 1.0,
                l_ref_m: 1.0,
                mag_u_inf_mps: 50.0,
                rho_inf: 1.225,
                cof_r_m: [0.25, 0.0, 0.0],
                drag_dir: [1.0, 0.0, 0.0],
                lift_dir: [0.0, 0.0, 1.0],
            },
            openfoam_version: None,
            inputs_sha256: None,
            source_files: Vec::new(),
        }
    }

    const PRODUCER: Producer = Producer {
        orion_version: "0.1.0",
        build_id: "abc",
        wsl_distribution: Some("Ubuntu"),
        created_utc: "2026-12-13T08:00:00Z",
    };

    #[test]
    fn fit_recovers_a_parabola_like_avides() {
        // The same check as AVIDES su2::tests::polar_fit_recovers_parabola.
        let pts: Vec<_> = [-2.0, 0.0, 2.0, 4.0, 6.0]
            .iter()
            .map(|&a| {
                let cl = 0.1 + 0.1 * a;
                point(a, cl, 0.008 + 0.045 * (cl - 0.05) * (cl - 0.05))
            })
            .collect();
        let f = fit_polar(&pts).unwrap();
        assert!((f.cd0 - 0.008).abs() < 1e-9, "{f:?}");
        assert!((f.k1 - 0.045).abs() < 1e-9);
        assert!((f.cl_alpha_per_deg - 0.1).abs() < 1e-9);
        assert!((f.cl0 - 0.1).abs() < 1e-9);
    }

    #[test]
    fn two_points_give_a_symmetric_polar_and_one_gives_none() {
        let f = fit_polar(&[point(0.0, 0.0, 0.01), point(4.0, 0.4, 0.018)]).unwrap();
        assert!((f.k1 - 0.05).abs() < 1e-12 && (f.cd0 - 0.01).abs() < 1e-12);
        assert!(fit_polar(&[point(0.0, 0.0, 0.01)]).is_none());
    }

    #[test]
    fn a_fit_with_falling_drag_is_refused() {
        let pts = [
            point(0.0, 0.0, 0.03),
            point(2.0, 0.2, 0.026),
            point(4.0, 0.4, 0.014),
        ];
        assert!(fit_polar(&pts).is_none());
    }

    #[test]
    fn body_axis_coefficients_are_rotated_into_wind_axes() {
        // Body-axis forces (dragDir = x, liftDir = z) at alpha = 10 deg.
        let a = 10f64.to_radians();
        let u = [a.cos(), 0.0, a.sin()];
        // A pure wind-axis lift of 1 and drag of 0.1 seen along body axes.
        let (cdw, clw) = (0.1, 1.0);
        let cx = cdw * a.cos() - clw * a.sin();
        let cz = cdw * a.sin() + clw * a.cos();
        let (cd, cl) = wind_axis_coefficients(cx, cz, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], u).unwrap();
        assert!(
            (cd - cdw).abs() < 1e-12 && (cl - clw).abs() < 1e-12,
            "{cd} {cl}"
        );
        // Already wind axes: unchanged.
        let lift = [-a.sin(), 0.0, a.cos()];
        let (cd, cl) = wind_axis_coefficients(0.1, 1.0, u, lift, u).unwrap();
        assert!((cd - 0.1).abs() < 1e-12 && (cl - 1.0).abs() < 1e-12);
        // Sideslip is refused.
        assert!(wind_axis_coefficients(
            0.1,
            1.0,
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.1, 0.0]
        )
        .is_err());
    }

    #[test]
    fn aero_cfd_block_has_only_the_keys_avides_accepts() {
        let pts: Vec<_> = [0.0, 2.0, 4.0, 6.0]
            .iter()
            .map(|&a| {
                let cl = 0.1 * a;
                point(a, cl, 0.02 + 0.1 * cl * cl)
            })
            .collect();
        let polar = build_polar(pts);
        let text = aero_cfd_toml(&polar, &PRODUCER).unwrap();
        let table: toml::Table = text.parse().unwrap();
        let a = table["aero_cfd"].as_table().unwrap();
        let mut keys: Vec<_> = a.keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["cd0", "cl_alpha_per_deg", "k1", "source"]);
        assert!((a["cd0"].as_float().unwrap() - 0.02).abs() < 1e-6);
        assert!((a["k1"].as_float().unwrap() - 0.1).abs() < 1e-6);
        assert!(a["source"]
            .as_str()
            .unwrap()
            .starts_with("ORION v0.1.0 CFD polar, 4 cases"));
        let json: serde_json::Value = serde_json::from_str(&polar_json(&polar, &PRODUCER)).unwrap();
        assert_eq!(json["schema"], "orion-polar");
        assert_eq!(json["points"].as_array().unwrap().len(), 4);
        let csv = polar_csv(&polar, &PRODUCER);
        assert_eq!(csv.lines().filter(|l| !l.starts_with('#')).count(), 5);
        assert!(
            csv.contains("# ORION v0.1.0 (build abc)")
                && csv.contains("# WSL2 distribution: Ubuntu")
        );
        assert_eq!(json["producer"]["build_id"], "abc");
    }

    #[test]
    fn an_out_of_range_fit_writes_no_aero_cfd_block() {
        let pts: Vec<_> = [0.0, 2.0, 4.0]
            .iter()
            .map(|&a| point(a, 0.1 * a, 0.02 + 3.0 * (0.1 * a) * (0.1 * a)))
            .collect();
        let polar = build_polar(pts);
        assert!(polar.fit.is_some());
        assert!(aero_cfd_toml(&polar, &PRODUCER).is_none());
    }

    fn write_case(dir: &Path, alpha: f64, coeffs: &[(u32, f64, f64)]) {
        let a = alpha.to_radians();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("0/U"),
            format!(
                "dimensions [0 1 -1 0 0 0 0];\n\ninternalField uniform ({} 0 {});\n",
                50.0 * a.cos(),
                50.0 * a.sin()
            ),
        )
        .unwrap();
        let lift = [-a.sin(), 0.0, a.cos()];
        std::fs::write(
            dir.join("system/controlDict"),
            format!(
                "application simpleFoam;\nfunctions\n{{\n    forceCoeffs1\n    {{\n        type            forceCoeffs;\n        liftDir         ({} {} {});\n        dragDir         ({} 0 {});\n        magUInf         50;\n        lRef            1;\n        Aref            2;\n        CofR            (0.25 0 0);\n        rhoInf          1.225;\n    }}\n}}\n",
                lift[0], lift[1], lift[2], a.cos(), a.sin()
            ),
        )
        .unwrap();
        let out = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&out).unwrap();
        let mut text = String::from("# Time Cm Cd Cl Cl(f) Cl(r)\n");
        for (i, cd, cl) in coeffs {
            text.push_str(&format!("{i}\t0.01\t{cd}\t{cl}\t0\t0\n"));
        }
        std::fs::write(out.join("forceCoeffs.dat"), text).unwrap();
        std::fs::write(
            dir.join("log.simpleFoam"),
            "/*---*\\\nBuild  : 11-abc\nExec   : simpleFoam\n",
        )
        .unwrap();
    }

    #[test]
    fn reads_a_case_point_from_its_files() {
        let tmp = std::env::temp_dir().join(format!("orion-polar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let case = tmp.join("alpha4");
        let rows: Vec<_> = (1..=80).map(|i| (i, 0.02, 0.4)).collect();
        write_case(&case, 4.0, &rows);
        let p = read_case_point(&case).unwrap();
        assert_eq!(p.case, "alpha4");
        assert!((p.alpha_deg - 4.0).abs() < 1e-9);
        assert!((p.cl - 0.4).abs() < 1e-12 && (p.cd - 0.02).abs() < 1e-12);
        assert!(p.converged);
        assert_eq!(p.samples_averaged, SETTLE_WINDOW);
        assert_eq!(p.last_iteration, 80);
        assert_eq!(p.references.a_ref_m2, 2.0);
        assert_eq!(p.openfoam_version.as_deref(), Some("11-abc"));
        assert_eq!(p.inputs_sha256.as_ref().map(|h| h.len()), Some(64));
        // ORN-C-011: each source file by case-relative path and SHA-256.
        let paths: Vec<&str> = p.source_files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths[1..], ["system/controlDict", "0/U"]);
        assert!(paths[0].starts_with("postProcessing/"), "{paths:?}");
        assert!(p.source_files.iter().all(|f| f.sha256.len() == 64));
        let json: serde_json::Value =
            serde_json::from_str(&polar_json(&build_polar(vec![p.clone()]), &PRODUCER)).unwrap();
        assert_eq!(json["schema_version"], "1.1");
        assert_eq!(json["converged"], true);
        assert_eq!(json["producer"]["openfoam_flavour"], "openfoam_org");
        assert_eq!(json["points"][0]["openfoam_flavour"], "openfoam_org");
        assert_eq!(
            json["points"][0]["source_files"][1]["path"],
            "system/controlDict"
        );

        let short = tmp.join("short");
        write_case(&short, 0.0, &[(1, 0.02, 0.0), (2, 0.021, 0.0)]);
        assert!(!read_case_point(&short).unwrap().converged);

        let drifting = tmp.join("drift");
        let rows: Vec<_> = (1..=80)
            .map(|i| (i, 0.02, 0.4 + 0.001 * i as f64))
            .collect();
        write_case(&drifting, 4.0, &rows);
        assert!(!read_case_point(&drifting).unwrap().converged);

        let empty = tmp.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let err = read_case_point(&empty).unwrap_err();
        assert!(err.contains("system/controlDict"), "{err}");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
