//! ADV-07: the shock-fitting aid. It reads the bow shock from a solved blunt-body case and writes
//! a new mesh whose grid lines follow the shock, with fine cells only across it.
//!
//! A captured shock is smeared over two or three cells in the direction normal to the shock, so
//! its thickness is set by the cell size across the shock alone. A refinement that splits every
//! cell near the shock both ways (what `refineMesh` and a uniform refinement do) also splits the
//! cells along the shock, which does not make the shock any thinner. The aid instead:
//!
//! 1. reads the shock curve `r_s(phi)` (distance from the body's centre against the angle from
//!    the stagnation line) from the pressure of a solved case: on each grid line round the body,
//!    the outermost point where the pressure is halfway between the freestream and the line's
//!    peak;
//! 2. writes a three-block mesh whose block faces follow that curve: body to `r_s - w`, the band
//!    `r_s - w` to `r_s + w`, and the band to an outer boundary a short margin outside the shock
//!    (so the outer boundary is fitted to the shock too). `w(phi)` is a number of the solved
//!    mesh's cells where it crosses the shock (four by default), so the band follows the local
//!    cell size round the body;
//! 3. splits the solved cells only across the band (in two by default), and keeps the
//!    tangential cell count of the solved case.
//!
//! The pass check (ADV-07.1) compares it with the isotropic refinement of the same coarse case:
//! the cells whose centres lie in the shock region `|r - r_s(phi)| <= w(phi)` are counted on both
//! meshes, and the shock thickness is the maximum-slope thickness on the stagnation line
//! (`(rho_2 - rho_1) / max |d rho / dx|`, with the density jump from the normal-shock relations).
//! The aid must cut the count by at least 30 percent while the thickness grows by no more than
//! 10 percent (the "same shock thickness" tolerance, fixed before the first run).

use crate::blunt_body::{write_flow_files, BluntGas, BluntSpec};
use crate::wedge_shock::write;
use std::f64::consts::FRAC_PI_2;
use std::path::Path;

/// ADV-07.1: the cell count in the shock region must fall by at least this percentage.
pub const REQUIRED_REDUCTION_PERCENT: f64 = 30.0;
/// The shock thickness counts as the same when it grows by no more than this percentage.
pub const SAME_THICKNESS_PERCENT: f64 = 10.0;
/// The file in a fitted case that holds the shock curve the mesh was fitted to (`phi r` lines).
pub const CURVE_FILE: &str = "constant/shockCurve";
/// The file in a fitted case that holds the fitted block sizes (`key value` lines).
pub const FIT_FILE: &str = "constant/shockFit";

/// The bow shock as a curve round the body: `(phi, r, h)` triples, `phi` the angle from the
/// stagnation line (0) to the shoulder plane (pi/2), `r` the distance from the body's centre, m,
/// and `h` the solved mesh's radial cell size where it crosses the shock there, m.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockCurve {
    pub points: Vec<(f64, f64, f64)>,
}

impl ShockCurve {
    /// The shock's distance from the body's centre at angle `phi` (linear between points, held
    /// at the ends).
    pub fn radius_at(&self, phi: f64) -> f64 {
        self.at(phi).0
    }

    /// The solved mesh's radial cell size across the shock at angle `phi`.
    pub fn cell_at(&self, phi: f64) -> f64 {
        self.at(phi).1
    }

    fn at(&self, phi: f64) -> (f64, f64) {
        let pts = &self.points;
        if phi <= pts[0].0 {
            return (pts[0].1, pts[0].2);
        }
        for w in pts.windows(2) {
            if phi <= w[1].0 {
                let f = (phi - w[0].0) / (w[1].0 - w[0].0);
                return (
                    w[0].1 + f * (w[1].1 - w[0].1),
                    w[0].2 + f * (w[1].2 - w[0].2),
                );
            }
        }
        let last = pts[pts.len() - 1];
        (last.1, last.2)
    }

    /// The text of [`CURVE_FILE`].
    pub fn to_text(&self) -> String {
        let mut s = String::from(
            "// ORION: shock curve the mesh is fitted to (angle rad, radius m, solved cell size m)\n",
        );
        for (phi, r, h) in &self.points {
            s.push_str(&format!("{phi:.10} {r:.10} {h:.10}\n"));
        }
        s
    }

    pub fn from_text(text: &str) -> Result<ShockCurve, String> {
        let mut points = Vec::new();
        for line in text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with("//"))
        {
            let mut it = line.split_whitespace().map(str::parse::<f64>);
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(a)), Some(Ok(b)), Some(Ok(h))) => points.push((a, b, h)),
                _ => {
                    return Err(format!(
                        "The shock curve line '{line}' is not three numbers. Write the fitted case \
                         again with `orion blunt-body CASE --shock-fit-from SOLVED_CASE`."
                    ))
                }
            }
        }
        if points.len() < 2 {
            return Err(
                "The shock curve has fewer than two points. Write the fitted case again \
                        with `orion blunt-body CASE --shock-fit-from SOLVED_CASE`."
                    .into(),
            );
        }
        Ok(ShockCurve { points })
    }
}

/// Reads the shock curve from the cell centres and pressures of a solved single- or multi-block
/// blunt-body case whose cells run tangentially fastest (`tangential` cells per row), rows from
/// the body outward.
pub fn detect_shock_curve(
    tangential: usize,
    centres: &[[f64; 3]],
    p: &[f64],
    freestream_pa: f64,
) -> Result<ShockCurve, String> {
    if tangential == 0 || centres.len() != p.len() || !centres.len().is_multiple_of(tangential) {
        return Err(format!(
            "The result has {} cells, which is not a whole number of rows of {tangential}. Run \
             postProcess -func writeCellCentres -latestTime on the solved case.",
            centres.len()
        ));
    }
    let rows = centres.len() / tangential;
    let polar = |c: [f64; 3]| (c[1].atan2(-c[0]), c[0].hypot(c[1]));
    let mut raw = Vec::new();
    for i in 0..tangential {
        let line: Vec<usize> = (0..rows).map(|k| k * tangential + i).collect();
        let peak = line.iter().map(|&c| p[c]).fold(f64::MIN, f64::max);
        if peak < 2.0 * freestream_pa {
            continue;
        }
        let level = freestream_pa + 0.5 * (peak - freestream_pa);
        let Some(k) = (0..rows).rev().find(|&k| p[line[k]] > level) else {
            continue;
        };
        if k + 1 >= rows {
            return Err(
                "The shock touches the outer boundary. Move the outer boundary out and run again."
                    .into(),
            );
        }
        let (a, b) = (line[k], line[k + 1]);
        let f = (level - p[b]) / (p[a] - p[b]);
        let pt = [
            centres[b][0] + f * (centres[a][0] - centres[b][0]),
            centres[b][1] + f * (centres[a][1] - centres[b][1]),
            0.0,
        ];
        let (phi, r) = polar(pt);
        let h = (polar(centres[b]).1 - polar(centres[a]).1).abs();
        raw.push((phi, r, h));
    }
    if raw.len() < tangential / 2 || raw.len() < 4 {
        return Err(format!(
            "A shock was found on only {} of {tangential} grid lines. Run the solver longer, until \
             the bow shock stands still.",
            raw.len()
        ));
    }
    raw.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Light smoothing (three-point average) of the radius, ends kept.
    let mut pts = raw.clone();
    for j in 1..raw.len() - 1 {
        pts[j].1 = (raw[j - 1].1 + raw[j].1 + raw[j + 1].1) / 3.0;
        pts[j].2 = (raw[j - 1].2 + raw[j].2 + raw[j + 1].2) / 3.0;
    }
    // The shock is symmetric about the stagnation line (zero slope there) and runs on straight
    // past the last line to the shoulder plane.
    let first = pts[0];
    let n = pts.len();
    let (a, b) = (pts[n - 2], pts[n - 1]);
    let last = b.1 + (FRAC_PI_2 - b.0) * (b.1 - a.1) / (b.0 - a.0);
    let mut points = vec![(0.0, first.1, first.2)];
    points.extend(pts.into_iter().filter(|q| q.0 > 0.0 && q.0 < FRAC_PI_2));
    points.push((FRAC_PI_2, last.max(b.1), b.2));
    Ok(ShockCurve { points })
}

/// The sizes of the fitted mesh, in cells of the solved (coarse) mesh where it crosses the
/// shock, so the band follows the local cell size round the body.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockFitSpec {
    /// Cells from the stagnation line round to the shoulder (all three blocks).
    pub tangential_cells: u32,
    /// Half the width of the band round the shock, in solved cells (the shock moves by about one
    /// solved cell when the mesh is refined).
    pub band_half_width_cells: f64,
    /// How many times finer than the solved cells the band's cells are across the shock.
    pub band_refinement: f64,
    /// Freestream layer between the band and the outer boundary, in solved cells.
    pub margin_cells: f64,
}

impl ShockFitSpec {
    /// The aid's defaults for a solved coarse case: keep its tangential count, split its cells
    /// in two only across the shock (one refinement level, as an isotropic refinement gives
    /// there), band four coarse cells each side, margin three.
    pub fn for_coarse(coarse: &BluntSpec) -> ShockFitSpec {
        ShockFitSpec {
            tangential_cells: coarse.tangential_cells,
            band_half_width_cells: 4.0,
            band_refinement: 2.0,
            margin_cells: 3.0,
        }
    }

    /// Cells across the band.
    pub fn band_cells(&self) -> u32 {
        (2.0 * self.band_half_width_cells * self.band_refinement).round() as u32
    }

    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.tangential_cells < 20 {
            out.push("Use at least 20 cells round the body. Enter 60.".into());
        }
        let sizes = [
            self.band_half_width_cells,
            self.band_refinement,
            self.margin_cells,
        ];
        if !sizes.iter().all(|v| v.is_finite() && *v > 0.0) {
            out.push("The band width, the refinement and the margin must be positive.".into());
        } else if self.band_refinement < 1.0
            || self.band_half_width_cells < 1.0
            || self.margin_cells < 1.0
        {
            out.push(
                "The band and the margin must each be at least one solved cell, and the band cells no \
                 larger than the solved cells. Enter 4, 2 and 3."
                    .into(),
            );
        }
        out
    }
}

/// What the fitted mesh came out as.
#[derive(Clone, Debug, PartialEq)]
pub struct FittedMesh {
    /// Radial cells of the three blocks (body side, band, outside).
    pub radial_cells: [u32; 3],
    pub tangential_cells: u32,
}

impl FittedMesh {
    pub fn cells(&self) -> u64 {
        u64::from(self.tangential_cells)
            * self.radial_cells.iter().map(|&n| u64::from(n)).sum::<u64>()
    }

    /// The blunt-body spec for reading the fitted case back (`--report`): the same flow, the
    /// fitted cell counts.
    pub fn report_spec(&self, flow: &BluntSpec) -> BluntSpec {
        BluntSpec {
            tangential_cells: self.tangential_cells,
            radial_cells: self.radial_cells.iter().sum(),
            ..flow.clone()
        }
    }

    pub fn to_text(&self) -> String {
        format!(
            "// ORION: fitted blunt-body mesh (shock-fitting aid)\ntangential {}\nradial {} {} {}\n",
            self.tangential_cells, self.radial_cells[0], self.radial_cells[1], self.radial_cells[2]
        )
    }

    pub fn from_text(text: &str) -> Result<FittedMesh, String> {
        let nums = |key: &str| -> Vec<u32> {
            text.lines()
                .find_map(|l| l.strip_prefix(key))
                .map(|rest| {
                    rest.split_whitespace()
                        .filter_map(|v| v.parse().ok())
                        .collect()
                })
                .unwrap_or_default()
        };
        let (t, r) = (nums("tangential "), nums("radial "));
        match (t.as_slice(), r.as_slice()) {
            ([t], [a, b, c]) => Ok(FittedMesh {
                tangential_cells: *t,
                radial_cells: [*a, *b, *c],
            }),
            _ => Err(format!(
                "{FIT_FILE} is not a fitted-mesh record. Write the fitted case again with \
                 `orion blunt-body CASE --shock-fit-from SOLVED_CASE`."
            )),
        }
    }
}

/// Writes the fitted case into `dir`: the three-block shock-fitted `blockMeshDict`, the flow of
/// `flow` (gas, Mach number, schemes) and the two records [`CURVE_FILE`] and [`FIT_FILE`].
pub fn write_fitted_blunt_body(
    dir: &Path,
    flow: &BluntSpec,
    curve: &ShockCurve,
    fit: &ShockFitSpec,
) -> Result<FittedMesh, Vec<String>> {
    let mut problems = flow.problems();
    problems.extend(fit.problems());
    let r = flow.radius_m;
    let hw = fit.band_half_width_cells;
    if curve
        .points
        .iter()
        .any(|&(_, rs, h)| rs - hw * h <= r * 1.02)
    {
        problems.push(
            "The band round the shock reaches the body. Enter a narrower band (a smaller band \
             half-width)."
                .into(),
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let one = |res: Result<(), String>| res.map_err(|e| vec![e]);
    // Each curve lies a number of local solved cells off the shock.
    let offsets = [-hw, hw, hw + fit.margin_cells];
    // Radial counts along the stagnation line, which every grid line shares.
    let (rs0, h0) = (curve.radius_at(0.0), curve.cell_at(0.0));
    let radial = [
        (((rs0 - hw * h0 - r) / h0).round() as u32).max(2),
        fit.band_cells().max(2),
        (fit.margin_cells.round() as u32).max(1),
    ];
    let dz = r * 0.05;
    let n_spline = 16;
    let curve_pt = |off: f64, phi: f64| {
        let rr = curve.radius_at(phi) + off * curve.cell_at(phi);
        (-rr * phi.cos(), rr * phi.sin())
    };
    let mut verts = vec![(-r, 0.0), (0.0, r)];
    for off in offsets {
        verts.push(curve_pt(off, 0.0));
        verts.push(curve_pt(off, FRAC_PI_2));
    }
    let mut text = String::from("scale 1;\nvertices\n(\n");
    for z in [0.0, dz] {
        for (x, y) in &verts {
            text.push_str(&format!("    ({x:.10} {y:.10} {z})\n"));
        }
    }
    text.push_str(");\nblocks\n(\n");
    let nt = fit.tangential_cells;
    for (b, nr) in radial.iter().enumerate() {
        let (ia, is, oa, os) = (2 * b, 2 * b + 1, 2 * b + 2, 2 * b + 3);
        text.push_str(&format!(
            "    hex ({ia} {is} {os} {oa} {} {} {} {}) ({nt} {nr} 1) simpleGrading (1 1 1)\n",
            ia + 8,
            is + 8,
            os + 8,
            oa + 8
        ));
    }
    let h = std::f64::consts::FRAC_1_SQRT_2;
    text.push_str(&format!(
        ");\nedges\n(\n    arc 0 1 ({:.10} {:.10} 0)\n    arc 8 9 ({:.10} {:.10} {dz})\n",
        -r * h,
        r * h,
        -r * h,
        r * h
    ));
    for (c, off) in offsets.iter().enumerate() {
        for (base, z) in [(0usize, 0.0), (8, dz)] {
            let pts: Vec<String> = (1..n_spline)
                .map(|k| {
                    let (x, y) = curve_pt(*off, FRAC_PI_2 * f64::from(k) / f64::from(n_spline));
                    format!("({x:.10} {y:.10} {z})")
                })
                .collect();
            text.push_str(&format!(
                "    spline {} {} ({})\n",
                base + 2 * c + 2,
                base + 2 * c + 3,
                pts.join(" ")
            ));
        }
    }
    let quad = |a: usize, b: usize| format!("({a} {b} {} {})", b + 8, a + 8);
    let outflow: Vec<String> = (0..3).map(|b| quad(2 * b + 1, 2 * b + 3)).collect();
    let axis: Vec<String> = (0..3).map(|b| quad(2 * b, 2 * b + 2)).collect();
    let sides: Vec<String> = (0..3)
        .flat_map(|b| {
            let (ia, is, oa, os) = (2 * b, 2 * b + 1, 2 * b + 2, 2 * b + 3);
            [
                format!("({ia} {is} {os} {oa})"),
                format!("({} {} {} {})", ia + 8, is + 8, os + 8, oa + 8),
            ]
        })
        .collect();
    text.push_str(&format!(
        ");\nboundary\n(\n    body {{ type wall; faces ({}); }}\n    farfield {{ type patch; faces ({}); }}\n    outflow {{ type patch; faces ({}); }}\n    axis {{ type symmetryPlane; faces ({}); }}\n    frontAndBack {{ type empty; faces ({}); }}\n);\n",
        quad(0, 1),
        quad(6, 7),
        outflow.join(" "),
        axis.join(" "),
        sides.join(" ")
    ));
    one(write(dir, "system/blockMeshDict", "dictionary", &text))?;
    let finest = curve.points.iter().map(|q| q.2).fold(f64::MAX, f64::min);
    write_flow_files(dir, flow, finest / fit.band_refinement)?;
    let mesh = FittedMesh {
        radial_cells: radial,
        tangential_cells: nt,
    };
    let put = |rel: &str, body: String| {
        let path = dir.join(rel);
        std::fs::write(&path, body).map_err(|e| {
            vec![format!(
                "Could not write {rel} ({}). Choose a folder you can write to.",
                e.kind()
            )]
        })
    };
    put(CURVE_FILE, curve.to_text())?;
    put(FIT_FILE, mesh.to_text())?;
    Ok(mesh)
}

/// The cell counts of a blunt-body case folder written by ORION: a fitted case's record
/// ([`FIT_FILE`]), or the single block of `blunt_body::write_blunt_body` read from its
/// `system/blockMeshDict`. `flow` gives everything else.
pub fn case_spec(dir: &Path, flow: &BluntSpec) -> Result<BluntSpec, String> {
    if let Ok(text) = std::fs::read_to_string(dir.join(FIT_FILE)) {
        return Ok(FittedMesh::from_text(&text)?.report_spec(flow));
    }
    let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).map_err(|e| {
        format!(
            "Could not read system/blockMeshDict ({}). Give a case written by `orion blunt-body`.",
            e.kind()
        )
    })?;
    let hexes: Vec<&str> = dict
        .lines()
        .filter(|l| l.trim_start().starts_with("hex ("))
        .collect();
    let cells = match hexes.as_slice() {
        [one] => one
            .split(')')
            .nth(1)
            .map(|c| {
                c.trim()
                    .trim_start_matches('(')
                    .split_whitespace()
                    .filter_map(|v| v.parse::<u32>().ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    match cells.as_slice() {
        [nt, nr, 1] => Ok(BluntSpec {
            tangential_cells: *nt,
            radial_cells: *nr,
            ..flow.clone()
        }),
        _ => Err(
            "The case is not a blunt-body case ORION wrote (one block, or a fitted case). \
                  Write it with `orion blunt-body`."
                .into(),
        ),
    }
}

/// Cells whose centres lie in the shock region `|r - r_s(phi)| <= half_width_cells h(phi)`
/// (`h` the solved mesh's cell size across the shock, from the curve).
pub fn cells_in_shock_region(
    centres: &[[f64; 3]],
    curve: &ShockCurve,
    half_width_cells: f64,
) -> usize {
    centres
        .iter()
        .filter(|c| {
            let phi = c[1].atan2(-c[0]);
            let r = c[0].hypot(c[1]);
            (r - curve.radius_at(phi)).abs() <= half_width_cells * curve.cell_at(phi)
        })
        .count()
}

/// The normal-shock density ratio of a perfect gas.
pub fn normal_shock_density_ratio(mach: f64, gamma: f64) -> f64 {
    let m2 = mach * mach;
    (gamma + 1.0) * m2 / ((gamma - 1.0) * m2 + 2.0)
}

/// The maximum-slope shock thickness of a stagnation-line profile `(distance upstream, rho)`
/// for a density jump of `jump` (kg/m^3): the jump over the steepest slope between neighbouring
/// cell centres.
pub fn max_slope_thickness(profile: &[(f64, f64)], jump: f64) -> f64 {
    let steepest = profile
        .windows(2)
        .map(|w| ((w[1].1 - w[0].1) / (w[1].0 - w[0].0)).abs())
        .fold(0.0, f64::max);
    if steepest > 0.0 {
        jump / steepest
    } else {
        f64::INFINITY
    }
}

/// One mesh's shock region read back.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockRegion {
    pub cells_total: usize,
    pub cells_in_region: usize,
    /// Maximum-slope thickness on the stagnation line, m.
    pub thickness_m: f64,
    /// Stand-off distance on the stagnation line, m.
    pub standoff_m: f64,
    /// The maximum-slope thickness along every grid line within 60 degrees of the stagnation
    /// line (radial distance, the jump from the line's own peak density), averaged, m.
    pub mean_line_thickness_m: f64,
}

/// See [`ShockRegion::mean_line_thickness_m`]: `rho` per cell, tangentially fastest.
pub fn mean_line_thickness(
    tangential: usize,
    centres: &[[f64; 3]],
    rho: &[f64],
    rho_inf: f64,
) -> f64 {
    let rows = centres.len() / tangential.max(1);
    let mut sum = 0.0;
    let mut n = 0usize;
    for i in 0..tangential {
        let line: Vec<(f64, f64)> = (0..rows)
            .map(|k| {
                let c = centres[k * tangential + i];
                (c[0].hypot(c[1]), rho[k * tangential + i])
            })
            .collect();
        let c0 = centres[i];
        if c0[1].atan2(-c0[0]) > 60f64.to_radians() {
            continue;
        }
        let peak = line.iter().map(|q| q.1).fold(f64::MIN, f64::max);
        let t = max_slope_thickness(&line, peak - rho_inf);
        if t.is_finite() {
            sum += t;
            n += 1;
        }
    }
    if n == 0 {
        f64::INFINITY
    } else {
        sum / n as f64
    }
}

/// Reads one solved blunt-body case's shock region (its latest time folder `time`).
pub fn read_shock_region(
    dir: &Path,
    time: &str,
    spec: &BluntSpec,
    curve: &ShockCurve,
    half_width_cells: f64,
) -> Result<ShockRegion, String> {
    if spec.gas != BluntGas::Perfect {
        return Err(
            "The shock-fitting check reads the density jump from the perfect-gas shock \
             relations. Run the cases with --gas perfect."
                .into(),
        );
    }
    let result = crate::blunt_body::case_report(dir, time, spec)?;
    let centres = crate::transonic_airfoil::internal_vectors(
        &std::fs::read_to_string(dir.join(time).join("C")).map_err(|e| {
            format!(
                "Could not read {time}/C ({}). Run `postProcess -func writeCellCentres -latestTime` in the case first.",
                e.kind()
            )
        })?,
    )?;
    let rho_inf = spec.pressure_pa / (spec.gas.model().gas_constant() * spec.temperature_k);
    let jump = rho_inf * (normal_shock_density_ratio(spec.mach, 1.4) - 1.0);
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(time).join(f))
            .map_err(|e| {
                format!(
                    "Could not read {time}/{f} ({}). Run rhoCentralFoam first.",
                    e.kind()
                )
            })
            .and_then(|t| crate::transonic_airfoil::internal_scalars(&t))
    };
    let (p, t) = (read("p")?, read("T")?);
    let gas_r = spec.gas.model().gas_constant();
    let rho: Vec<f64> = p.iter().zip(&t).map(|(p, t)| p / (gas_r * t)).collect();
    Ok(ShockRegion {
        mean_line_thickness_m: mean_line_thickness(
            spec.tangential_cells as usize,
            &centres,
            &rho,
            rho_inf,
        ),
        cells_total: centres.len(),
        cells_in_region: cells_in_shock_region(&centres, curve, half_width_cells),
        thickness_m: max_slope_thickness(&result.profile, jump),
        standoff_m: result.standoff_m,
    })
}

/// ADV-07.1: the aid against the isotropic refinement.
#[derive(Clone, Debug, PartialEq)]
pub struct AidComparison {
    pub before: ShockRegion,
    pub after: ShockRegion,
}

impl AidComparison {
    /// Percentage fall of the shock-region cell count.
    pub fn reduction_percent(&self) -> f64 {
        100.0 * (1.0 - self.after.cells_in_region as f64 / self.before.cells_in_region as f64)
    }

    /// Percentage change of the shock thickness (positive: thicker after the aid).
    pub fn thickness_change_percent(&self) -> f64 {
        100.0 * (self.after.thickness_m / self.before.thickness_m - 1.0)
    }

    pub fn passes(&self) -> bool {
        self.reduction_percent() >= REQUIRED_REDUCTION_PERCENT
            && self.thickness_change_percent() <= SAME_THICKNESS_PERCENT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(
        nt: usize,
        nr: usize,
        rs: impl Fn(f64) -> f64,
        outer: f64,
    ) -> (Vec<[f64; 3]>, Vec<f64>) {
        let (mut c, mut p) = (Vec::new(), Vec::new());
        for k in 0..nr {
            for i in 0..nt {
                let phi = FRAC_PI_2 * (i as f64 + 0.5) / nt as f64;
                let r = 1.0 + (outer - 1.0) * (k as f64 + 0.5) / nr as f64;
                c.push([-r * phi.cos(), r * phi.sin(), 0.0]);
                p.push(if r < rs(phi) { 100.0 } else { 1.0 });
            }
        }
        (c, p)
    }

    #[test]
    fn adv_07_detects_a_synthetic_shock_curve() {
        let rs = |phi: f64| 1.4 + 0.5 * phi * phi;
        let (c, p) = synthetic(40, 60, rs, 3.5);
        let curve = detect_shock_curve(40, &c, &p, 1.0).unwrap();
        assert_eq!(curve.points[0].0, 0.0);
        assert_eq!(curve.points.last().unwrap().0, FRAC_PI_2);
        let cell = 2.5 / 60.0;
        for phi in [0.1, 0.5, 1.0, 1.4] {
            assert!(
                (curve.radius_at(phi) - rs(phi)).abs() < 1.5 * cell,
                "phi {phi}"
            );
        }
        let back = ShockCurve::from_text(&curve.to_text()).unwrap();
        assert_eq!(back.points.len(), curve.points.len());
        assert!((back.radius_at(0.7) - curve.radius_at(0.7)).abs() < 1e-8);
    }

    #[test]
    fn adv_07_no_shock_names_the_fix() {
        let (c, _) = synthetic(30, 30, |_| 0.0, 3.0);
        let p = vec![1.0; c.len()];
        let e = detect_shock_curve(30, &c, &p, 1.0).unwrap_err();
        assert!(e.contains("Run the solver longer"), "{e}");
        let e = detect_shock_curve(7, &c, &p, 1.0).unwrap_err();
        assert!(e.contains("rows"), "{e}");
    }

    #[test]
    fn adv_07_region_count_and_thickness() {
        let curve = ShockCurve {
            points: vec![(0.0, 1.5, 0.05), (FRAC_PI_2, 1.5, 0.05)],
        };
        let (c, _) = synthetic(20, 50, |_| 0.0, 3.5);
        // Cell centres every 0.05 radially: those within 2 cells (0.1) of r = 1.5 are 4 rows.
        assert_eq!(cells_in_shock_region(&c, &curve, 2.0), 4 * 20);
        // A ramp of 1 over 0.2 in density: thickness 0.2.
        let profile: Vec<(f64, f64)> = (0..10)
            .map(|k| {
                let x = 0.1 * k as f64;
                (x, (1.0 - (x - 0.3) / 0.2).clamp(0.0, 1.0))
            })
            .collect();
        assert!((max_slope_thickness(&profile, 1.0) - 0.2).abs() < 1e-9);
        assert!((normal_shock_density_ratio(10.0, 1.4) - 5.714285714).abs() < 1e-6);
    }

    #[test]
    fn adv_07_fitted_case_is_written_and_read_back() {
        let dir = std::env::temp_dir().join(format!("orion-shock-fit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let coarse = BluntSpec {
            tangential_cells: 60,
            radial_cells: 40,
            ..BluntSpec::default()
        };
        let r = coarse.radius_m;
        let h = coarse.axis_cell_m();
        let curve = ShockCurve {
            points: vec![
                (0.0, 1.40 * r, h),
                (0.8, 1.6 * r, 1.3 * h),
                (FRAC_PI_2, 2.3 * r, 2.0 * h),
            ],
        };
        let fit = ShockFitSpec::for_coarse(&coarse);
        let mesh = write_fitted_blunt_body(&dir, &coarse, &curve, &fit).unwrap();
        assert_eq!(mesh.tangential_cells, 60);
        // Band: 8 coarse cells wide at half size = 16 cells; inside: (0.40 R - 4 h) / h.
        assert_eq!(mesh.radial_cells[1], 16);
        assert_eq!(
            mesh.radial_cells[0],
            ((0.40 * r - 4.0 * h) / h).round() as u32
        );
        let dict = std::fs::read_to_string(dir.join("system/blockMeshDict")).unwrap();
        assert_eq!(dict.matches("hex (").count(), 3);
        assert_eq!(dict.matches("spline").count(), 6);
        let back =
            FittedMesh::from_text(&std::fs::read_to_string(dir.join(FIT_FILE)).unwrap()).unwrap();
        assert_eq!(back, mesh);
        let report = back.report_spec(&coarse);
        assert_eq!(report.radial_cells, mesh.radial_cells.iter().sum::<u32>());
        assert_eq!(case_spec(&dir, &coarse).unwrap(), report);
        let single = dir.join("single");
        crate::blunt_body::write_blunt_body(&single, &coarse).unwrap();
        let read = case_spec(&single, &BluntSpec::default()).unwrap();
        assert_eq!((read.tangential_cells, read.radial_cells), (60, 40));
        assert!(dir.join("0/U").exists() && dir.join("system/controlDict").exists());
        // A band that would reach the body is refused and nothing is written.
        let wide = ShockFitSpec {
            band_half_width_cells: 20.0,
            ..fit
        };
        let dir2 = dir.join("wide");
        let e = write_fitted_blunt_body(&dir2, &coarse, &curve, &wide).unwrap_err();
        assert!(e.iter().any(|p| p.contains("narrower band")), "{e:?}");
        assert!(!dir2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
