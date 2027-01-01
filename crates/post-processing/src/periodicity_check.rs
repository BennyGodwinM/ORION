//! NUM-18, periodicity half: a check of the cyclic patch pairs of a solved case. A periodic
//! boundary must give the same flow on both sides of the pair: what leaves through one patch
//! enters through the other. For each pair of `cyclic` patches the check compares, face by face
//! and in total:
//!
//! - the geometry: both patches hold the same number of faces, and for a translational pair
//!   each face's area vector is the negative of its partner's;
//! - the flux `phi`: the net flux through one patch is minus the net flux through the other;
//! - the pressure force `sum(p S)`, which for a translational pair is equal and opposite on
//!   the two patches because the pressure is the same on both sides of the pair;
//! - the momentum flux `sum(phi U)`, equal and opposite in the same way.
//!
//! The pressure force and the momentum flux need face values of `p` and `U` on the pair, and
//! OpenFOAM v2406 writes none for a cyclic patch of `p` or `U` (it writes `phi`'s). Then the
//! report says those two were not checked rather than comparing the owner cells' values, which
//! differ across the pair by the real gradient.
//!
//! A pair whose totals differ by more than the tolerance is reported as not periodic, with the
//! usual causes. A pair that is not translational (a rotational cyclic) is checked for the
//! flux and the face count only, because its vectors turn from one side to the other; the
//! report says so. `cyclicAMI` pairs, whose faces do not match one to one, are listed as not
//! checked.

use std::path::Path;

/// The default tolerance of the mismatch between the two sides, percent.
pub const DEFAULT_TOLERANCE_PERCENT: f64 = 0.5;

/// A cyclic patch pair in the mesh's boundary file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CyclicPair {
    pub first: String,
    pub second: String,
    /// Whether the pair is a `cyclicAMI` (not matched face to face).
    pub ami: bool,
}

/// What the check reads for one side of a pair, per face in the patch's face order.
#[derive(Clone, Debug, PartialEq)]
pub struct SideData {
    pub area_vector: Vec<[f64; 3]>,
    /// Face value of the pressure times the density (Pa), when the result file writes one for
    /// the patch (OpenFOAM does not always write a value for a cyclic patch).
    pub pressure: Option<Vec<f64>>,
    pub flux: Vec<f64>,
    pub velocity: Option<Vec<[f64; 3]>>,
}

/// One pair's result.
#[derive(Clone, Debug, PartialEq)]
pub struct PairCheck {
    pub first: String,
    pub second: String,
    pub faces: usize,
    /// `Some` when the face counts differ: `(first, second)`.
    pub face_count_mismatch: Option<(usize, usize)>,
    /// Whether the area vectors cancel face by face (a translational pair).
    pub translational: bool,
    /// Largest `|S1 + S2|` over `|S1|`, percent (translational pairs; 0 otherwise).
    pub geometry_mismatch_percent: f64,
    /// Net flux through each patch and the mismatch `|a + b|` over the larger of
    /// `sum|phi|` of the two, percent.
    pub flux: (f64, f64),
    pub flux_mismatch_percent: f64,
    /// Pressure force on each patch and the mismatch `|Fa + Fb|` over the larger magnitude.
    pub pressure_force: Option<([f64; 3], [f64; 3])>,
    pub pressure_force_mismatch_percent: f64,
    /// Momentum flux through each patch, mismatch as the pressure force's.
    pub momentum_flux: Option<([f64; 3], [f64; 3])>,
    pub momentum_flux_mismatch_percent: f64,
    pub tolerance_percent: f64,
    pub periodic: bool,
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `|a + b|` over the larger of `|a|` and `|b|`, in percent (0 when both are 0).
fn mismatch_percent(a: [f64; 3], b: [f64; 3]) -> f64 {
    let scale = norm(a).max(norm(b));
    if scale > 0.0 {
        norm(add(a, b)) / scale * 100.0
    } else {
        0.0
    }
}

/// Compares the two sides of one pair (see the module text). The two sides must hold the same
/// number of faces in every list; otherwise the face-count mismatch is reported and nothing
/// else is compared.
pub fn check_pair(
    first: (&str, &SideData),
    second: (&str, &SideData),
    tolerance_percent: f64,
) -> Result<PairCheck, String> {
    if !tolerance_percent.is_finite() || tolerance_percent < 0.0 {
        return Err(ui_text::tr!(
            "post_processing.periodicity_check.the_tolerance_must_be_a_percentage"
        )
        .to_string());
    }
    let (name_a, a) = first;
    let (name_b, b) = second;
    let mut out = PairCheck {
        first: name_a.to_string(),
        second: name_b.to_string(),
        faces: a.area_vector.len(),
        face_count_mismatch: None,
        translational: false,
        geometry_mismatch_percent: 0.0,
        flux: (0.0, 0.0),
        flux_mismatch_percent: 0.0,
        pressure_force: None,
        pressure_force_mismatch_percent: 0.0,
        momentum_flux: None,
        momentum_flux_mismatch_percent: 0.0,
        tolerance_percent,
        periodic: false,
    };
    let (na, nb) = (a.area_vector.len(), b.area_vector.len());
    let lists_ok = [
        a.pressure.as_ref().map_or(na, Vec::len),
        a.flux.len(),
        b.pressure.as_ref().map_or(nb, Vec::len),
        b.flux.len(),
    ]
    .iter()
    .zip([na, na, nb, nb])
    .all(|(l, n)| *l == n);
    if !lists_ok {
        return Err(ui_text::tr!(
            "post_processing.periodicity_check.the_values_of_patches_and_do",
            name_a = name_a,
            name_b = name_b
        ));
    }
    if na != nb {
        out.face_count_mismatch = Some((na, nb));
        return Ok(out);
    }
    // Geometry: a translational pair has opposite face normals (within about 3 degrees) and
    // the same face areas; a rotational pair's normals turn and only the flux is compared.
    let mut worst = 0.0f64;
    let mut turned = 0.0f64;
    for (sa, sb) in a.area_vector.iter().zip(&b.area_vector) {
        let (la, lb) = (norm(*sa), norm(*sb));
        if la > 0.0 && lb > 0.0 {
            let units = add(sa.map(|c| c / la), sb.map(|c| c / lb));
            turned = turned.max(norm(units));
            worst = worst.max(norm(add(*sa, *sb)) / la * 100.0);
        }
    }
    out.translational = turned <= 0.05;
    out.geometry_mismatch_percent = if out.translational { worst } else { 0.0 };
    // Flux.
    let (fa, fb): (f64, f64) = (a.flux.iter().sum(), b.flux.iter().sum());
    let sum_abs: f64 = a.flux.iter().chain(&b.flux).map(|v| v.abs()).sum();
    // The net flux is the scale; when both nets are tiny against the faces' own flux (a pair
    // that carries no through-flow), a thousandth of the face flux stands in.
    let scale = fa.abs().max(fb.abs()).max(1e-3 * sum_abs / 2.0);
    out.flux = (fa, fb);
    out.flux_mismatch_percent = if scale > 0.0 {
        (fa + fb).abs() / scale * 100.0
    } else {
        0.0
    };
    // Vector sums only mean something when the two sides are not rotated against each other.
    if out.translational {
        let force = |s: &SideData, p: &[f64]| {
            s.area_vector.iter().zip(p).fold([0.0; 3], |t, (sv, p)| {
                add(t, [p * sv[0], p * sv[1], p * sv[2]])
            })
        };
        if let (Some(pa), Some(pb)) = (&a.pressure, &b.pressure) {
            let (fa, fb) = (force(a, pa), force(b, pb));
            out.pressure_force = Some((fa, fb));
            out.pressure_force_mismatch_percent = mismatch_percent(fa, fb);
        }
        if let (Some(ua), Some(ub)) = (&a.velocity, &b.velocity) {
            let flux = |s: &SideData, u: &[[f64; 3]]| {
                s.flux
                    .iter()
                    .zip(u)
                    .fold([0.0; 3], |t, (f, v)| add(t, [f * v[0], f * v[1], f * v[2]]))
            };
            let (ma, mb) = (flux(a, ua), flux(b, ub));
            out.momentum_flux = Some((ma, mb));
            out.momentum_flux_mismatch_percent = mismatch_percent(ma, mb);
        }
    }
    out.periodic = out.flux_mismatch_percent <= tolerance_percent
        && out.geometry_mismatch_percent <= tolerance_percent
        && out.pressure_force_mismatch_percent <= tolerance_percent
        && out.momentum_flux_mismatch_percent <= tolerance_percent;
    Ok(out)
}

/// The result for a case.
#[derive(Clone, Debug, PartialEq)]
pub struct PeriodicityCheck {
    pub pairs: Vec<PairCheck>,
    /// `cyclicAMI` pairs, which are not matched face to face and so not checked.
    pub not_checked: Vec<CyclicPair>,
    pub tolerance_percent: f64,
    /// Every checked pair is periodic.
    pub periodic: bool,
}

impl PeriodicityCheck {
    pub fn report(&self) -> String {
        let mut out = String::new();
        if self.pairs.is_empty() && self.not_checked.is_empty() {
            return ui_text::tr!("post_processing.periodicity_check.the_case_has_no_cyclic_patch")
                .to_string();
        }
        for p in &self.pairs {
            out.push_str(&ui_text::tr!(
                "post_processing.periodicity_check.cyclic_pair_faces_each",
                p = p.first,
                second = p.second,
                faces = p.faces
            ));
            if let Some((a, b)) = p.face_count_mismatch {
                out.push_str(&ui_text::tr!(
                    "post_processing.periodicity_check.face_count_has_faces_and_has",
                    p = p.first,
                    a = a,
                    second = p.second,
                    b = b
                ));
                continue;
            }
            if p.translational {
                out.push_str(&ui_text::tr!(
                    "post_processing.periodicity_check.geometry_area_vectors_cancel_worst",
                    geometry_mismatch_percent = format!("{:.4}", p.geometry_mismatch_percent)
                ));
            } else {
                out.push_str(ui_text::tr!(
                    "post_processing.periodicity_check.geometry_the_pair_is_rotational_so"
                ));
            }
            out.push_str(&ui_text::tr!(
                "post_processing.periodicity_check.flux_and_mismatch_percent",
                flux = format!("{:.6e}", p.flux.0),
                flux2 = format!("{:.6e}", p.flux.1),
                flux_mismatch_percent = format!("{:.4}", p.flux_mismatch_percent)
            ));
            if let Some((a, b)) = p.pressure_force {
                out.push_str(&ui_text::tr!(
                    "post_processing.periodicity_check.pressure_force_and_mismatch_percent",
                    a = format!("{:.4e}", a[0]),
                    a2 = format!("{:.4e}", a[1]),
                    a3 = format!("{:.4e}", a[2]),
                    b = format!("{:.4e}", b[0]),
                    b2 = format!("{:.4e}", b[1]),
                    b3 = format!("{:.4e}", b[2]),
                    pressure_force_mismatch_percent =
                        format!("{:.4}", p.pressure_force_mismatch_percent)
                ));
            }
            if let Some((a, b)) = p.momentum_flux {
                out.push_str(&ui_text::tr!(
                    "post_processing.periodicity_check.momentum_flux_and_mismatch_percent",
                    a = format!("{:.4e}", a[0]),
                    a2 = format!("{:.4e}", a[1]),
                    a3 = format!("{:.4e}", a[2]),
                    b = format!("{:.4e}", b[0]),
                    b2 = format!("{:.4e}", b[1]),
                    b3 = format!("{:.4e}", b[2]),
                    momentum_flux_mismatch_percent =
                        format!("{:.4}", p.momentum_flux_mismatch_percent)
                ));
            }
            if p.translational && p.pressure_force.is_none() {
                out.push_str(ui_text::tr!(
                    "post_processing.periodicity_check.pressure_force_not_checked_the_result"
                ));
            }
            if p.translational && p.momentum_flux.is_none() {
                out.push_str(ui_text::tr!(
                    "post_processing.periodicity_check.momentum_flux_not_checked_the_result"
                ));
            }
            out.push_str(&ui_text::tr!(
                "post_processing.periodicity_check.tolerance_percent",
                tr = if p.periodic {
                    ui_text::tr!("post_processing.periodicity_check.periodic")
                } else {
                    ui_text::tr!("post_processing.periodicity_check.not_periodic")
                },
                tolerance_percent = p.tolerance_percent
            ));
        }
        for n in &self.not_checked {
            out.push_str(&ui_text::tr!(
                "post_processing.periodicity_check.cyclic_pair_is_a_cyclicami_its",
                n = n.first,
                second = n.second
            ));
        }
        if self.periodic {
            out.push_str(ui_text::tr!(
                "post_processing.periodicity_check.the_result_is_periodic_across_every"
            ));
        } else {
            out.push_str(ui_text::tr!(
                "post_processing.periodicity_check.not_periodic_a_periodic_setup_gave"
            ));
        }
        out
    }
}

/// The cyclic pairs named in a `constant/polyMesh/boundary` text: each patch of type `cyclic`
/// or `cyclicAMI` with its `neighbourPatch`, every pair once (the first name sorts first).
pub fn cyclic_pairs(boundary_text: &str) -> Vec<CyclicPair> {
    let text = crate::poly_mesh::strip_comments(boundary_text);
    let mut pairs: Vec<CyclicPair> = Vec::new();
    let mut lines = text.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if line.is_empty()
            || line.parse::<usize>().is_ok()
            || line.contains(['{', '}', ';', '(', ')'])
        {
            continue;
        }
        let name = line.to_string();
        let mut patch_type = String::new();
        let mut neighbour = String::new();
        while let Some(&inner) = lines.peek() {
            if inner == "{" {
                lines.next();
                continue;
            }
            if inner == "}" {
                lines.next();
                break;
            }
            let entry = lines.next().unwrap().trim_end_matches(';');
            if let Some(v) = entry.strip_prefix("type") {
                patch_type = v.trim().to_string();
            } else if let Some(v) = entry.strip_prefix("neighbourPatch") {
                neighbour = v.trim().to_string();
            }
        }
        if (patch_type == "cyclic" || patch_type == "cyclicAMI") && !neighbour.is_empty() {
            let (first, second) = if name <= neighbour {
                (name, neighbour)
            } else {
                (neighbour, name)
            };
            let pair = CyclicPair {
                first,
                second,
                ami: patch_type == "cyclicAMI",
            };
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
    }
    pairs
}

/// The check of `case_dir`'s latest result. `density` scales a kinematic pressure and flux
/// (use 1 for a compressible solver's Pa and kg/s).
pub fn check_case(
    case_dir: &Path,
    density: f64,
    tolerance_percent: f64,
) -> Result<PeriodicityCheck, String> {
    use crate::flow_balance::patch_scalars;
    let boundary_text = std::fs::read_to_string(case_dir.join("constant/polyMesh/boundary"))
        .map_err(|e| {
            ui_text::tr!(
                "post_processing.periodicity_check.the_case_has_no_readable_constant",
                kind = e.kind()
            )
        })?;
    let all = cyclic_pairs(&boundary_text);
    let (ami, conformal): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| p.ami);
    let defs = crate::poly_mesh::parse_boundary(&crate::poly_mesh::strip_comments(&boundary_text))
        .map_err(|_| {
            ui_text::tr!("post_processing.periodicity_check.the_mesh_boundary_file_could_not")
                .to_string()
        })?;
    if conformal.is_empty() {
        return Ok(PeriodicityCheck {
            pairs: Vec::new(),
            not_checked: ami,
            tolerance_percent,
            periodic: true,
        });
    }
    let time = crate::field_reader::find_latest_time_dir(case_dir).ok_or(ui_text::tr!(
        "post_processing.periodicity_check.the_case_has_no_written_result"
    ))?;
    let points = crate::foam_files::read_points(&case_dir.join("constant/polyMesh/points"))
        .map_err(|e| {
            ui_text::tr!(
                "post_processing.periodicity_check.the_mesh_points_could_not_be",
                problem = e.problem()
            )
        })?;
    let faces =
        crate::foam_files::read_faces(&case_dir.join("constant/polyMesh/faces")).map_err(|e| {
            ui_text::tr!(
                "post_processing.periodicity_check.the_mesh_faces_could_not_be",
                problem = e.problem()
            )
        })?;
    let read_text = |name: &str| -> Result<String, String> {
        crate::foam_files::read_boundary_field_text(&time.join(name))
            .map(|t| crate::poly_mesh::strip_comments(&t))
            .map_err(|e| {
                ui_text::tr!(
                    "post_processing.periodicity_check.the_field_could_not_be_read",
                    name = name,
                    problem = e.problem()
                )
            })
    };
    let (p_text, phi_text) = (read_text("p")?, read_text("phi")?);
    let u_text = read_text("U").ok();
    let side = |name: &str| -> Result<SideData, String> {
        let def = defs.iter().find(|d| d.name == name).ok_or_else(|| {
            ui_text::tr!(
                "post_processing.periodicity_check.the_cyclic_patch_is_not_in",
                name = name
            )
        })?;
        let n = def.n_faces;
        let mut area_vector = Vec::with_capacity(n);
        for face_index in def.start_face..def.start_face + n {
            let face = faces.get(face_index).ok_or(ui_text::tr!(
                "post_processing.periodicity_check.the_mesh_faces_do_not_match"
            ))?;
            area_vector.push(crate::domain_balance::area_vector(&points, face));
        }
        let pressure =
            patch_scalars(&p_text, name, n).map(|v| v.into_iter().map(|x| x * density).collect());
        let flux = patch_scalars(&phi_text, name, n)
            .ok_or_else(|| {
                ui_text::tr!(
                    "post_processing.periodicity_check.the_flux_of_patch_has_no",
                    name = name
                )
            })?
            .into_iter()
            .map(|v| v * density)
            .collect();
        let velocity = u_text
            .as_ref()
            .and_then(|t| crate::domain_balance::patch_vectors(t, name, n));
        Ok(SideData {
            area_vector,
            pressure,
            flux,
            velocity,
        })
    };
    let mut pairs = Vec::new();
    for pair in &conformal {
        let (a, b) = (side(&pair.first)?, side(&pair.second)?);
        pairs.push(check_pair(
            (&pair.first, &a),
            (&pair.second, &b),
            tolerance_percent,
        )?);
    }
    let periodic = pairs.iter().all(|p| p.periodic);
    Ok(PeriodicityCheck {
        pairs,
        not_checked: ami,
        tolerance_percent,
        periodic,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(sign: f64, phi: f64, p: f64) -> SideData {
        SideData {
            area_vector: vec![[sign * 0.5, 0.0, 0.0]; 4],
            pressure: Some(vec![p; 4]),
            flux: vec![sign * phi; 4],
            velocity: Some(vec![[1.0, 0.0, 0.0]; 4]),
        }
    }

    /// NUM-18: a pair whose flux, pressure force and momentum flux cancel is periodic; the
    /// report says so.
    #[test]
    fn test_num_18_matching_cyclic_pair_is_periodic() {
        let c = check_pair(
            ("left", &side(-1.0, 0.25, 7.0)),
            ("right", &side(1.0, 0.25, 7.0)),
            0.5,
        )
        .unwrap();
        assert!(c.translational && c.periodic, "{c:?}");
        assert!(c.flux_mismatch_percent < 1e-9);
        assert!(c.pressure_force_mismatch_percent < 1e-9);
        assert!(c.momentum_flux_mismatch_percent < 1e-9);
        let report = PeriodicityCheck {
            pairs: vec![c],
            not_checked: vec![],
            tolerance_percent: 0.5,
            periodic: true,
        }
        .report();
        assert!(
            report.contains("Cyclic pair left / right (4 faces each)"),
            "{report}"
        );
        assert!(report.contains("The result is periodic across every checked pair."));
    }

    /// NUM-18: a flux that leaks (2 percent), a pressure that differs across the pair, or a
    /// different face count are each found, and the report names the usual causes.
    #[test]
    fn test_num_18_non_periodic_results_are_found() {
        let leaking = check_pair(
            ("left", &side(-1.0, 0.25, 7.0)),
            ("right", &side(1.0, 0.255, 7.0)),
            0.5,
        )
        .unwrap();
        assert!(!leaking.periodic);
        assert!(
            (leaking.flux_mismatch_percent - 1.96).abs() < 0.05,
            "{leaking:?}"
        );
        let pressure = check_pair(
            ("left", &side(-1.0, 0.25, 7.0)),
            ("right", &side(1.0, 0.25, 7.2)),
            0.5,
        )
        .unwrap();
        assert!(!pressure.periodic);
        assert!(pressure.pressure_force_mismatch_percent > 2.0);
        let mut short = side(1.0, 0.25, 7.0);
        short.area_vector.pop();
        short.pressure.as_mut().unwrap().pop();
        short.flux.pop();
        short.velocity.as_mut().unwrap().pop();
        let counts = check_pair(("left", &side(-1.0, 0.25, 7.0)), ("right", &short), 0.5).unwrap();
        assert_eq!(counts.face_count_mismatch, Some((4, 3)));
        assert!(!counts.periodic);
        let report = PeriodicityCheck {
            pairs: vec![leaking, counts],
            not_checked: vec![],
            tolerance_percent: 0.5,
            periodic: false,
        }
        .report();
        assert!(report.contains("NOT PERIODIC"), "{report}");
        assert!(report.contains("do not match"), "{report}");
        assert!(report.contains("checkMesh"), "{report}");
    }

    /// NUM-18: a rotational pair (vectors that turn) is checked for flux only, and bad
    /// arguments and list lengths are refused with the fix.
    #[test]
    fn test_num_18_rotational_pair_and_bad_inputs() {
        let mut turned = side(1.0, 0.25, 7.0);
        turned.area_vector = vec![[0.0, 0.5, 0.0]; 4];
        let c = check_pair(("a", &side(-1.0, 0.25, 7.0)), ("b", &turned), 0.5).unwrap();
        assert!(!c.translational);
        assert!(c.pressure_force.is_none());
        assert!(c.periodic, "flux matches: {c:?}");
        assert!(check_pair(("a", &turned), ("b", &turned), -1.0).is_err());
        let mut bad = side(1.0, 0.25, 7.0);
        bad.flux.pop();
        assert!(check_pair(("a", &bad), ("b", &bad), 0.5)
            .unwrap_err()
            .contains("Run the solver again"));
    }

    /// NUM-18: cyclic pairs come from the boundary file once each; an AMI pair is flagged.
    #[test]
    fn test_num_18_cyclic_pairs_are_read_from_the_boundary_file() {
        let text = "FoamFile { }\n3\n(\n    left\n    {\n        type cyclic;\n        \
                    neighbourPatch right;\n        nFaces 4;\n        startFace 10;\n    }\n    \
                    right\n    {\n        type cyclic;\n        neighbourPatch left;\n        \
                    nFaces 4;\n        startFace 14;\n    }\n    wall\n    {\n        type wall;\n        \
                    nFaces 4;\n        startFace 18;\n    }\n)\n";
        let pairs = cyclic_pairs(text);
        assert_eq!(
            pairs,
            vec![CyclicPair {
                first: "left".into(),
                second: "right".into(),
                ami: false
            }]
        );
        let ami = text.replace("type cyclic;", "type cyclicAMI;");
        assert!(cyclic_pairs(&ami)[0].ami);
        assert!(cyclic_pairs("1\n(\n    wall\n    {\n        type wall;\n    }\n)\n").is_empty());
    }
}
