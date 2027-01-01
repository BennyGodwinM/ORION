//! PST-07: y+ on each wall exactly as OpenFOAM's `yPlus` function object computes it, so the
//! maximum ORION shows is the maximum `yPlus` prints.
//!
//! The function object (OpenFOAM v2406 `functionObjects::yPlus`) uses, per wall patch:
//! - a patch whose `nut` condition is a wall function: that wall function's own `yPlus()`;
//! - any other wall patch: `y sqrt(nuEff |snGrad U|) / nu`.
//!
//! Every formula needs the same three mesh quantities, computed here the way OpenFOAM does
//! (`primitiveMeshTools::makeFaceCentresAndAreas` / `makeCellCentresAndVols`, `nearWallDist`,
//! `fvPatch::delta`), not ORION's quicker display approximations:
//! - `y`: the distance from the owner cell centre to the nearest wall face among the face and
//!   its point neighbours on the same patch (`cellDistFuncs::smallestDist`);
//! - `delta`: the wall-normal distance from the owner cell centre to the face centre, whose
//!   inverse is the patch's `deltaCoeffs`, so `|snGrad U| = |U_cell - U_wall| / delta`;
//! - and the cell values `U` and `k` with the patch values `U` and `nut` of the time read.
//!
//! Supported wall functions: `nutkWallFunction`, `nutLowReWallFunction`,
//! `nutUSpaldingWallFunction` and `nutUWallFunction`. Another wall function (rough, blended or
//! tabulated) leaves its patch with a message naming why, never a guessed value.

use std::collections::BTreeMap;
use std::path::Path;

use crate::compact_mesh::{FaceSet, Index};
use crate::field_reader::ResultFields;
use crate::poly_mesh::{strip_comments, BoundaryPatchDef, PolyMesh};
use crate::wall_treatment::{block_entries, named_block};

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn mag(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// One wall face's OpenFOAM geometry (see the module notes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallGeometry {
    /// `nearWallDist`: owner cell centre to the nearest neighbouring wall face, m.
    pub y: f64,
    /// `nf & (Cf - C)`: the inverse of the patch's `deltaCoeffs`, m.
    pub delta: f64,
}

/// A face's centre and area vector, as `primitiveMeshTools::makeFaceCentresAndAreas`.
pub fn face_centre_and_area<I: Index>(points: &[V3], face: &[I]) -> (V3, V3) {
    let p = |i: usize| points[face[i % face.len()].ix()];
    if face.len() == 3 {
        let c = scale(add(add(p(0), p(1)), p(2)), 1.0 / 3.0);
        return (c, scale(cross(sub(p(1), p(0)), sub(p(2), p(0))), 0.5));
    }
    let n = face.len();
    let mut centre = [0.0; 3];
    for i in 0..n {
        centre = add(centre, p(i));
    }
    let centre = scale(centre, 1.0 / n as f64);
    let (mut sum_n, mut sum_a, mut sum_ac) = ([0.0; 3], 0.0, [0.0; 3]);
    for i in 0..n {
        let (this, next) = (p(i), p(i + 1));
        let c = add(add(this, next), centre);
        let normal = cross(sub(next, this), sub(centre, this));
        let a = mag(normal);
        sum_n = add(sum_n, normal);
        sum_a += a;
        sum_ac = add(sum_ac, scale(c, a));
    }
    if sum_a < 1e-150 {
        (centre, [0.0; 3])
    } else {
        (scale(sum_ac, 1.0 / (3.0 * sum_a)), scale(sum_n, 0.5))
    }
}

/// The centres of the listed cells, as `primitiveMeshTools::makeCellCentresAndVols`: face
/// pyramids from the mean of the cell's face centres, weighted by volume.
fn cell_centres(
    cells: &[usize],
    cell_faces: &BTreeMap<usize, Vec<usize>>,
    face_geo: &dyn Fn(usize) -> (V3, V3),
    owner: &[u32],
) -> BTreeMap<usize, V3> {
    let mut out = BTreeMap::new();
    for &cell in cells {
        let Some(faces) = cell_faces.get(&cell) else {
            continue;
        };
        let geo: Vec<(V3, V3)> = faces.iter().map(|&f| face_geo(f)).collect();
        let mut est = [0.0; 3];
        for (c, _) in &geo {
            est = add(est, *c);
        }
        let est = scale(est, 1.0 / geo.len() as f64);
        let (mut sum, mut vol) = ([0.0; 3], 0.0);
        for (&f, (fc, sf)) in faces.iter().zip(&geo) {
            // Signed by owner/neighbour as OpenFOAM does: a concave (snappyHexMesh) cell has
            // negative pyramids that must count as such.
            let pyr3 = if owner[f] as usize == cell {
                dot(*sf, sub(*fc, est))
            } else {
                dot(*sf, sub(est, *fc))
            };
            let pc = add(scale(*fc, 0.75), scale(est, 0.25));
            sum = add(sum, scale(pc, pyr3));
            vol += pyr3;
        }
        let centre = if vol.abs() > 1e-300 {
            scale(sum, 1.0 / vol)
        } else {
            est
        };
        out.insert(cell, centre);
    }
    out
}

/// The point of triangle `(a, b, c)` nearest `p` (Ericson, Real-Time Collision Detection 5.1.5).
fn nearest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add(b, scale(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1.0 / (va + vb + vc);
    add(a, add(scale(ab, vb * denom), scale(ac, vc * denom)))
}

/// Distance from `p` to a face: the nearest of the triangles fanned from its centre (what
/// `face::nearestPoint` does for a face of more than three points).
fn distance_to_face<I: Index>(p: V3, points: &[V3], face: &[I], centre: V3) -> f64 {
    let at = |i: usize| points[face[i].ix()];
    if face.len() == 3 {
        let q = nearest_on_triangle(p, at(0), at(1), at(2));
        return mag(sub(p, q));
    }
    (0..face.len())
        .map(|i| {
            let a = at(i);
            let b = at((i + 1) % face.len());
            mag(sub(p, nearest_on_triangle(p, a, b, centre)))
        })
        .fold(f64::INFINITY, f64::min)
}

/// The cells that own a wall face, and each one's faces (internal and boundary).
fn wall_cell_faces(
    owner: &[u32],
    neighbour: &[u32],
    boundary: &[BoundaryPatchDef],
) -> (
    std::collections::BTreeSet<usize>,
    BTreeMap<usize, Vec<usize>>,
) {
    let wall_cells: std::collections::BTreeSet<usize> = boundary
        .iter()
        .filter(|p| p.patch_type == "wall")
        .flat_map(|p| (p.start_face..p.start_face + p.n_faces).map(|f| owner[f] as usize))
        .collect();
    let mut cell_faces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    if wall_cells.is_empty() {
        return (wall_cells, cell_faces);
    }
    // A flag a cell, so the pass over every face does one array read, not a tree search.
    let cell_count = owner.iter().max().map_or(0, |&m| m as usize + 1);
    let mut is_wall_cell = vec![false; cell_count];
    for &c in &wall_cells {
        is_wall_cell[c] = true;
    }
    for (f, o) in owner.iter().enumerate() {
        if is_wall_cell[*o as usize] {
            cell_faces.entry(*o as usize).or_default().push(f);
        }
    }
    for (f, n) in neighbour.iter().enumerate() {
        if is_wall_cell.get(*n as usize) == Some(&true) {
            cell_faces.entry(*n as usize).or_default().push(f);
        }
    }
    (wall_cells, cell_faces)
}

/// PST-16: the faces `wall_geometry` and the wall-face list read — every face of every cell that
/// owns a wall face — as ascending indices, so a streamed read can keep just these.
pub fn wall_faces_needed(
    owner: &[u32],
    neighbour: &[u32],
    boundary: &[BoundaryPatchDef],
) -> Vec<u32> {
    let (_, cell_faces) = wall_cell_faces(owner, neighbour, boundary);
    let mut needed: Vec<u32> = cell_faces
        .into_values()
        .flatten()
        .map(|f| f as u32)
        .collect();
    needed.sort_unstable();
    needed.dedup();
    needed
}

/// PST-07: every wall face's OpenFOAM `y` and `delta`, keyed by patch, faces in patch order.
/// The mesh arrays are assumed consistent (`load_poly_mesh` validates them first).
pub fn wall_geometry<F: FaceSet>(
    points: &[V3],
    faces: &F,
    owner: &[u32],
    neighbour: &[u32],
    boundary: &[BoundaryPatchDef],
) -> BTreeMap<String, Vec<WallGeometry>> {
    let walls: Vec<&BoundaryPatchDef> =
        boundary.iter().filter(|p| p.patch_type == "wall").collect();
    let (wall_cells, cell_faces) = wall_cell_faces(owner, neighbour, boundary);
    if wall_cells.is_empty() {
        return BTreeMap::new();
    }
    let face_of = |f: usize| faces.face(f).expect("a face of the mesh");
    let face_geo = |f: usize| face_centre_and_area(points, face_of(f));
    let cells: Vec<usize> = wall_cells.into_iter().collect();
    let centres = cell_centres(&cells, &cell_faces, &face_geo, owner);

    let mut out = BTreeMap::new();
    for patch in walls {
        let range = patch.start_face..patch.start_face + patch.n_faces;
        let geo: Vec<(V3, V3)> = range.clone().map(face_geo).collect();
        // The patch's point -> faces map (local face indices).
        let mut point_faces: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, f) in range.clone().enumerate() {
            for &p in face_of(f) {
                point_faces.entry(p).or_default().push(i);
            }
        }
        let mut entries = Vec::with_capacity(patch.n_faces);
        for (i, f) in range.clone().enumerate() {
            let cc = centres[&(owner[f] as usize)];
            let (fc, sf) = geo[i];
            let area = mag(sf);
            let nf = if area > 0.0 {
                scale(sf, 1.0 / area)
            } else {
                [0.0; 3]
            };
            let delta = dot(nf, sub(fc, cc)).abs();
            let mut near: Vec<usize> = face_of(f)
                .iter()
                .flat_map(|p| point_faces[p].iter().copied())
                .collect();
            near.sort_unstable();
            near.dedup();
            let y = near
                .iter()
                .map(|&j| distance_to_face(cc, points, face_of(patch.start_face + j), geo[j].0))
                .fold(f64::INFINITY, f64::min);
            entries.push(WallGeometry { y, delta });
        }
        out.insert(patch.name.clone(), entries);
    }
    out
}

/// The wall-function coefficients (`wallFunctionCoefficients`), with OpenFOAM's defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coefficients {
    cmu: f64,
    kappa: f64,
    e: f64,
}

impl Coefficients {
    fn read(body: &str) -> Self {
        Self {
            // not-ui-text: OpenFOAM keyword
            cmu: entry_number(body, "Cmu").unwrap_or(0.09),
            kappa: entry_number(body, "kappa").unwrap_or(0.41),
            e: entry_number(body, "E").unwrap_or(9.8),
        }
    }

    /// `calcYPlusLam`: the y+ where the viscous and log sublayers meet.
    fn y_plus_lam(&self) -> f64 {
        let mut ypl = 11.0_f64;
        for _ in 0..10 {
            ypl = (self.e * ypl).max(1.0).ln() / self.kappa;
        }
        ypl
    }
}

/// `key number;` at the top level of an entry body.
fn entry_number(body: &str, key: &str) -> Option<f64> {
    body.split(';').find_map(|s| {
        let mut words = s.split_whitespace();
        (words.next()? == key).then(|| words.next()?.parse().ok())?
    })
}

/// The patch's `nut` model (`type`) and its `nut` and `U` patch values.
struct PatchInputs<'a> {
    nut_type: Option<&'a str>,
    nut_body: &'a str,
    nut_w: Vec<f64>,
    u_w: Vec<V3>,
}

/// The numbers of a `value` entry: `uniform x`, `uniform (x y z)`, `nonuniform List<T> N (...)`
/// or `nonuniform List<T> N{x}`, expanded to `n` items of `width` numbers each.
fn value_numbers(body: &str, n: usize, width: usize) -> Option<Vec<f64>> {
    let start = body
        .split(';')
        .find(|s| s.split_whitespace().next() == Some("value"))?;
    let rest = start.trim_start().strip_prefix("value")?.trim();
    let numbers = |text: &str| -> Option<Vec<f64>> {
        text.replace(['(', ')', '{', '}'], " ")
            .split_whitespace()
            .map(|t| t.parse().ok())
            .collect()
    };
    if let Some(u) = rest.strip_prefix("uniform") {
        let one = numbers(u)?;
        return (one.len() == width).then(|| one.repeat(n));
    }
    let list = rest.strip_prefix("nonuniform")?.trim_start();
    let list = list.split_once('>').map_or(list, |(_, r)| r).trim_start();
    let open = list.find(['(', '{'])?;
    let count: usize = list[..open].trim().parse().ok()?;
    if count != n {
        return None;
    }
    let all = numbers(&list[open..])?;
    if list[open..].starts_with('{') {
        (all.len() == width).then(|| all.repeat(n))
    } else {
        (all.len() == n * width).then_some(all)
    }
}

/// The `boundaryField` entry bodies of a field file, by patch name.
fn boundary_entries(text: &str) -> BTreeMap<String, String> {
    let cleaned = strip_comments(text);
    named_block(&cleaned, "boundaryField")
        .map(block_entries)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// One wall patch's y+ (or why it has none) and the `nut` model that decided the formula.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchYPlus {
    /// The `nut` condition type, or `None` for a case with no `nut` field (laminar).
    pub model: Option<String>,
    /// Per face, in patch order; the error names why and what to do.
    pub values: Result<Vec<f64>, String>,
}

/// PST-07: y+ on every wall patch of `mesh` from the time directory `time_dir`'s `U`, `k` and
/// `nut` (see the module notes). `Err` only when nothing can be computed (no `U`, no `nu`,
/// mesh geometry missing).
pub fn case_y_plus(
    time_dir: &Path,
    mesh: &PolyMesh,
    fields: &ResultFields,
    nu: Option<f64>,
) -> Result<BTreeMap<String, PatchYPlus>, String> {
    let nu = nu.ok_or(ui_text::tr!(
        "post_processing.y_plus.no_kinematic_viscosity_was_found"
    ))?;
    let n = mesh.cell_centers.len();
    let u = fields.vector_slice("U", n).ok_or(ui_text::tr!(
        "post_processing.y_plus.the_time_read_has_no_per"
    ))?;
    let k = fields.scalar_slice("k", n);
    let read = |name: &str| {
        crate::foam_files::read_boundary_field_text(&time_dir.join(name)).map_err(|e| {
            ui_text::tr!(
                "post_processing.y_plus.the_field_could_not_be_read",
                name = name,
                problem = e.problem()
            )
        })
    };
    let u_entries = boundary_entries(&read("U")?);
    // No nut file: a laminar case (nut = 0 on every wall).
    let nut_entries = if time_dir.join("nut").is_file() {
        Some(boundary_entries(&read("nut")?))
    } else {
        None
    };
    let mut out = BTreeMap::new();
    for (patch, faces) in &mesh.wall_faces {
        let Some(geometry) = mesh.wall_geometry.get(patch) else {
            return Err(ui_text::tr!("post_processing.y_plus.the_mesh_s_wall_geometry_was").into());
        };
        let m = faces.len();
        let nut_body = nut_entries.as_ref().and_then(|e| e.get(patch));
        let model = nut_body.and_then(|b| {
            b.split(';').find_map(|s| {
                let mut w = s.split_whitespace();
                (w.next()? == "type").then(|| w.next().map(str::to_string))?
            })
        });
        let values = (|| {
            let u_body = u_entries.get(patch).ok_or(ui_text::tr!(
                "post_processing.y_plus.u_has_no_entry_for_patch",
                patch = patch
            ))?;
            let u_type = u_body.split(';').find_map(|s| {
                let mut w = s.split_whitespace();
                (w.next()? == "type").then(|| w.next())?
            });
            // Conditions OpenFOAM writes without a value: the wall velocity they impose.
            let u_w: Vec<V3> = if u_type == Some("noSlip") {
                vec![[0.0; 3]; m]
            } else if matches!(u_type, Some("slip" | "zeroGradient")) {
                faces
                    .iter()
                    .map(|wf| {
                        let uc = u[wf.owner_cell];
                        if u_type == Some("slip") {
                            // The cell velocity without its wall-normal part.
                            sub(uc, scale(wf.normal, dot(uc, wf.normal)))
                        } else {
                            uc
                        }
                    })
                    .collect()
            } else {
                value_numbers(u_body, m, 3)
                    .ok_or(ui_text::tr!(
                        "post_processing.y_plus.u_on_patch_has_no_readable",
                        patch = patch
                    ))?
                    .chunks(3)
                    .map(|c| [c[0], c[1], c[2]])
                    .collect()
            };
            let nut_w = match nut_body {
                None => vec![0.0; m],
                Some(b) => value_numbers(b, m, 1).ok_or(ui_text::tr!(
                    "post_processing.y_plus.nut_on_patch_has_no_readable",
                    patch = patch
                ))?,
            };
            let inputs = PatchInputs {
                nut_type: model.as_deref(),
                nut_body: nut_body.map_or("", String::as_str),
                nut_w,
                u_w,
            };
            patch_y_plus(&inputs, faces, geometry, &u, k.as_deref(), nu)
        })();
        out.insert(patch.clone(), PatchYPlus { model, values });
    }
    Ok(out)
}

/// PST-07: replaces each wall sample's estimated y+ with OpenFOAM's where `case_y_plus` gives
/// one, returning which method the samples now carry (naming every patch left on the estimate
/// and why).
pub fn apply_to_samples(
    time_dir: &Path,
    mesh: &PolyMesh,
    fields: &ResultFields,
    nu: Option<f64>,
    samples: &mut [crate::derived_fields::WallFaceSample],
) -> crate::derived_fields::YPlusMethod {
    use crate::derived_fields::YPlusMethod;
    let estimate = |why: String| {
        YPlusMethod::Estimate(ui_text::tr!(
            "post_processing.y_plus.y_is_the_laminar_estimate_from",
            why = why
        ))
    };
    let patches = match case_y_plus(time_dir, mesh, fields, nu) {
        Ok(p) => p,
        Err(e) => return estimate(e),
    };
    let mut problems = Vec::new();
    for (patch, result) in &patches {
        match &result.values {
            Ok(values) => {
                for s in samples.iter_mut().filter(|s| &s.patch == patch) {
                    if let Some(v) = values.get(s.index_in_patch) {
                        s.y_plus = *v;
                    }
                }
            }
            Err(e) => problems.push(format!("{patch}: {e}")),
        }
    }
    if problems.is_empty() {
        YPlusMethod::OpenFoam
    } else {
        estimate(problems.join("; "))
    }
}

/// One patch's y+ per face, by its `nut` model.
fn patch_y_plus(
    inputs: &PatchInputs,
    faces: &[crate::poly_mesh::WallFace],
    geometry: &[WallGeometry],
    u: &[V3],
    k: Option<&[f64]>,
    nu: f64,
) -> Result<Vec<f64>, String> {
    let coeffs = Coefficients::read(inputs.nut_body);
    let y_plus_lam = coeffs.y_plus_lam();
    let per_face = |i: usize| {
        let wf = &faces[i];
        let g = geometry[i];
        let mag_up = mag(sub(u[wf.owner_cell], inputs.u_w[i]));
        let mag_grad_u = mag_up / g.delta;
        let nu_eff = nu + inputs.nut_w[i];
        let viscous = g.y * (nu_eff * mag_grad_u).sqrt() / nu;
        (wf.owner_cell, g, mag_up, mag_grad_u, viscous)
    };
    let model = inputs.nut_type.unwrap_or("");
    let values = match model {
        "nutkWallFunction" => {
            let k = k.ok_or(ui_text::tr!(
                "post_processing.y_plus.nutkwallfunction_needs_the_turbulent"
            ))?;
            (0..faces.len())
                .map(|i| {
                    let (cell, g, _, _, viscous) = per_face(i);
                    let inertial = coeffs.cmu.powf(0.25) * g.y * k[cell].sqrt() / nu;
                    if y_plus_lam > inertial {
                        viscous
                    } else {
                        inertial
                    }
                })
                .collect()
        }
        "nutLowReWallFunction" => (0..faces.len()).map(|i| per_face(i).4).collect(),
        "nutUSpaldingWallFunction" => {
            let max_iter = entry_number(inputs.nut_body, "maxIter").unwrap_or(10.0) as usize;
            let tolerance = entry_number(inputs.nut_body, "tolerance").unwrap_or(0.01);
            (0..faces.len())
                .map(|i| {
                    let (_, g, mag_up, mag_grad_u, _) = per_face(i);
                    let ut = spalding_u_tau(
                        mag_up,
                        mag_grad_u,
                        g.y,
                        nu,
                        inputs.nut_w[i],
                        coeffs,
                        max_iter,
                        tolerance,
                    );
                    g.y * ut / nu
                })
                .collect()
        }
        "nutUWallFunction" => (0..faces.len())
            .map(|i| {
                let (_, g, mag_up, _, viscous) = per_face(i);
                let kappa_re = coeffs.kappa * mag_up * g.y / nu;
                let mut yp = y_plus_lam;
                let mut iter = 0;
                loop {
                    let last = yp;
                    yp = (kappa_re + yp) / (1.0 + (coeffs.e * yp).ln());
                    iter += 1;
                    if !((yp - last).abs() / y_plus_lam > 0.01 && iter < 10) {
                        break;
                    }
                }
                let yp = yp.max(0.0);
                if y_plus_lam > yp {
                    viscous
                } else {
                    yp
                }
            })
            .collect(),
        other if other.ends_with("WallFunction") => {
            return Err(ui_text::tr!(
                "post_processing.y_plus.orion_does_not_compute_y_for",
                other = other
            ))
        }
        // No wall function (or a laminar case): the function object's plain-wall formula.
        _ => (0..faces.len()).map(|i| per_face(i).4).collect(),
    };
    Ok(values)
}

/// `nutUSpaldingWallFunction::calcUTau` for one face: Newton iterations on Spalding's law,
/// seeded with `sqrt((nut_w + nu) |snGrad U|)`.
#[allow(clippy::too_many_arguments)]
fn spalding_u_tau(
    mag_up: f64,
    mag_grad_u: f64,
    y: f64,
    nu: f64,
    nut_w: f64,
    c: Coefficients,
    max_iter: usize,
    tolerance: f64,
) -> f64 {
    const ROOT_VSMALL: f64 = 1.0e-150;
    let mut ut = ((nut_w + nu) * mag_grad_u).sqrt();
    if ut <= ROOT_VSMALL {
        return 0.0;
    }
    let mut iter = 0;
    loop {
        let ku = (c.kappa * mag_up / ut).min(50.0);
        let fku = ku.exp() - 1.0 - ku * (1.0 + 0.5 * ku);
        let f = -ut * y / nu + mag_up / ut + 1.0 / c.e * (fku - 1.0 / 6.0 * ku * ku * ku);
        let df = y / nu + mag_up / (ut * ut) + 1.0 / c.e * ku * fku / ut;
        let next = ut + f / df;
        let err = ((ut - next) / ut).abs();
        ut = next;
        iter += 1;
        if !(ut > ROOT_VSMALL && err > tolerance && iter < max_iter) {
            break;
        }
    }
    ut.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compact_mesh::CompactFaces;
    use crate::poly_mesh::WallFace;

    /// One 1 x 1 x 1 hex on a wall at y = 0 (the bottom face is patch "wall", face 5).
    fn unit_cube() -> (Vec<V3>, Vec<Vec<usize>>, Vec<u32>, Vec<BoundaryPatchDef>) {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        // Outward-facing (OpenFOAM orders a boundary face's points so the normal points out).
        let faces = vec![
            vec![0, 4, 7, 3],
            vec![1, 2, 6, 5],
            vec![3, 7, 6, 2],
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
        ];
        let boundary = vec![
            BoundaryPatchDef {
                name: "sides".into(),
                patch_type: "patch".into(),
                n_faces: 5,
                start_face: 0,
            },
            BoundaryPatchDef {
                name: "wall".into(),
                patch_type: "wall".into(),
                n_faces: 1,
                start_face: 5,
            },
        ];
        (points, faces, vec![0u32; 6], boundary)
    }

    #[test]
    fn test_pst_07_wall_geometry_of_a_unit_cube_is_half_a_cell() {
        let (points, faces, owner, boundary) = unit_cube();
        let geo = wall_geometry(
            &points,
            &CompactFaces::from_small(&faces),
            &owner,
            &[],
            &boundary,
        );
        let g = geo["wall"][0];
        assert!((g.y - 0.5).abs() < 1e-12, "{g:?}");
        assert!((g.delta - 0.5).abs() < 1e-12, "{g:?}");
        assert!(!geo.contains_key("sides"));
    }

    #[test]
    fn test_pst_07_cell_centre_is_volume_weighted_not_face_average() {
        // A trapezoidal prism: the face at y = 1 is tilted to y = 1 + x, so the mean of the
        // face centres is not the centroid. Exact centroid height: (7/6) / (3/2) = 7/9.
        let (mut points, faces, owner, boundary) = unit_cube();
        points[2] = [1.0, 2.0, 0.0];
        points[6] = [1.0, 2.0, 1.0];
        let geo = wall_geometry(
            &points,
            &CompactFaces::from_small(&faces),
            &owner,
            &[],
            &boundary,
        );
        let g = geo["wall"][0];
        assert!((g.delta - 7.0 / 9.0).abs() < 1e-12, "{g:?}");
        assert!((g.y - 7.0 / 9.0).abs() < 1e-12, "{g:?}");
    }

    #[test]
    fn test_pst_07_value_entries_parse_every_written_form() {
        assert_eq!(
            value_numbers("type x; value uniform 0;", 3, 1),
            Some(vec![0.0; 3])
        );
        assert_eq!(
            value_numbers("value uniform (1 2 3);", 2, 3),
            Some(vec![1.0, 2.0, 3.0, 1.0, 2.0, 3.0])
        );
        assert_eq!(
            value_numbers("value nonuniform List<scalar> 2(0.5 1e-3);", 2, 1),
            Some(vec![0.5, 1e-3])
        );
        assert_eq!(
            value_numbers("value nonuniform List<scalar>\n3\n(\n1\n2\n3\n)\n;", 3, 1),
            Some(vec![1.0, 2.0, 3.0])
        );
        assert_eq!(
            value_numbers("value nonuniform List<scalar> 4{7};", 4, 1),
            Some(vec![7.0; 4])
        );
        assert_eq!(
            value_numbers("value nonuniform List<scalar> 2(1 2);", 3, 1),
            None
        );
        assert_eq!(value_numbers("type noSlip;", 3, 3), None);
    }

    #[test]
    fn test_pst_07_y_plus_lam_matches_openfoam() {
        let c = Coefficients::read("");
        // OpenFOAM v2406 prints yPlusLam 11.5301 for kappa 0.41, E 9.8.
        assert!((c.y_plus_lam() - 11.53).abs() < 0.01, "{}", c.y_plus_lam());
    }

    fn one_face_inputs(
        model: &str,
        nut_w: f64,
    ) -> (PatchInputs<'_>, Vec<WallFace>, Vec<WallGeometry>) {
        (
            PatchInputs {
                nut_type: Some(model),
                nut_body: "",
                nut_w: vec![nut_w],
                u_w: vec![[0.0; 3]],
            },
            vec![WallFace {
                owner_cell: 0,
                ..Default::default()
            }],
            vec![WallGeometry {
                y: 1e-3,
                delta: 1e-3,
            }],
        )
    }

    #[test]
    fn test_pst_07_k_wall_function_uses_k_above_y_plus_lam_and_the_gradient_below() {
        let nu = 1e-5;
        let (inputs, faces, geo) = one_face_inputs("nutkWallFunction", 0.0);
        // Inertial: Cmu^0.25 y sqrt(k) / nu = 0.5477 * 1e-3 * 1 / 1e-5 = 54.77.
        let y = patch_y_plus(&inputs, &faces, &geo, &[[10.0, 0.0, 0.0]], Some(&[1.0]), nu).unwrap();
        assert!((y[0] - 0.09_f64.powf(0.25) * 100.0).abs() < 1e-9, "{y:?}");
        // k tiny: inertial 0.0548 < yPlusLam, so y sqrt(nuEff |dU/dn|)/nu = 1e-3 sqrt(1e-5 * 1e3)/1e-5.
        let y = patch_y_plus(&inputs, &faces, &geo, &[[1.0, 0.0, 0.0]], Some(&[1e-6]), nu).unwrap();
        assert!(
            (y[0] - 1e-3 * (1e-5_f64 * 1e3).sqrt() / 1e-5).abs() < 1e-9,
            "{y:?}"
        );
        let missing = patch_y_plus(&inputs, &faces, &geo, &[[1.0, 0.0, 0.0]], None, nu);
        assert!(missing
            .unwrap_err()
            .contains("needs the turbulent kinetic energy k"));
    }

    #[test]
    fn test_pst_07_low_re_and_plain_walls_include_nut_in_nu_eff() {
        let nu = 1e-5;
        for model in ["nutLowReWallFunction", "calculated"] {
            let (inputs, faces, geo) = one_face_inputs(model, 3e-5);
            let y = patch_y_plus(&inputs, &faces, &geo, &[[2.0, 0.0, 0.0]], None, nu).unwrap();
            let expected = 1e-3 * (4e-5_f64 * 2.0 / 1e-3).sqrt() / 1e-5;
            assert!((y[0] - expected).abs() < 1e-9, "{model}: {y:?}");
        }
    }

    #[test]
    fn test_pst_07_spalding_u_tau_satisfies_spaldings_law() {
        let nu = 1e-5;
        // nut_w consistent with the converged wall (as in a solved case), so the Newton seed
        // is close; OpenFOAM's 10-iteration cap would stop short from a poor seed, and ORION
        // copies that cap on purpose.
        let (inputs, faces, geo) = one_face_inputs("nutUSpaldingWallFunction", 3.2e-5);
        let up = 10.0;
        let y = patch_y_plus(&inputs, &faces, &geo, &[[up, 0.0, 0.0]], None, nu).unwrap()[0];
        // Spalding: y+ = u+ + (1/E)(e^(k u+) - 1 - k u+ - (k u+)^2/2 - (k u+)^3/6), u+ = U/uTau.
        let ut = y * nu / 1e-3;
        let up_plus = up / ut;
        let ku = 0.41 * up_plus;
        let law = up_plus + (ku.exp() - 1.0 - ku - ku * ku / 2.0 - ku * ku * ku / 6.0) / 9.8;
        assert!((law - y).abs() / y < 0.01, "y+ {y} vs law {law}");
    }

    #[test]
    fn test_pst_07_unsupported_wall_function_names_why() {
        let (inputs, faces, geo) = one_face_inputs("nutURoughWallFunction", 0.0);
        let e = patch_y_plus(&inputs, &faces, &geo, &[[1.0, 0.0, 0.0]], None, 1e-5).unwrap_err();
        assert!(e.contains("nutURoughWallFunction"), "{e}");
    }
}
