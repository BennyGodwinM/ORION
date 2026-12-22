//! ADV-06: the shock as a surface — where it is and how strong.
//!
//! Method (the Mach-normal shock sensor of Pagendarm and Seitz, used in the shock-capturing
//! literature since Lovely and Haimes 1999): a shock is where the flow crosses the pressure
//! gradient at the speed of sound, `M_n = (U . grad p) / (c |grad p|) = 1`, inside a layer that
//! has a strong pressure gradient. Every cell gets the Green-Gauss pressure gradient; the
//! surface `M_n = 1` is then cut out of the mesh (`iso_surface`) and only its triangles in
//! cells whose `|grad p|` is at least `strength_fraction` of the largest in the case are kept.
//! The strength of each triangle is the pressure ratio found by walking from its cell along the
//! gradient, downstream and upstream, until the gradient has died away; the angle is that
//! between the shock and the upstream flow.

use crate::contours::cell_to_point;
use crate::iso_surface::iso_surface;
use crate::vtk_export::ExportMesh;

/// How the detector reads the pressure field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShockOptions {
    /// A cell is in a shock layer when its `|grad p|` is at least this fraction of the largest.
    pub strength_fraction: f64,
}

impl Default for ShockOptions {
    fn default() -> Self {
        Self {
            strength_fraction: 0.2,
        }
    }
}

/// One triangle of the shock surface.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockTriangle {
    pub points: [[f64; 3]; 3],
    /// The static pressure ratio across the shock where this triangle is.
    pub pressure_ratio: f64,
    /// The angle between the shock and the upstream flow, degrees.
    pub angle_deg: f64,
    pub area_m2: f64,
}

/// The detected shock.
#[derive(Clone, Debug, PartialEq)]
pub struct ShockSurface {
    pub triangles: Vec<ShockTriangle>,
    pub area_m2: f64,
    /// Area-weighted mean pressure ratio across the shock, and the largest.
    pub mean_pressure_ratio: f64,
    pub max_pressure_ratio: f64,
    /// The area-weighted median angle between the shock and the upstream flow, degrees. The
    /// median keeps the ends of the sheet (where it meets a wall, a corner or the edge of the
    /// domain) from pulling the angle.
    pub angle_deg: f64,
    /// Area-weighted centre of the surface.
    pub centroid: [f64; 3],
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A face's centre and its area vector (Newell), pointing the way the face's points wind.
fn face_geometry(points: &[V3], face: &[usize]) -> (V3, V3) {
    let n = face.len() as f64;
    let mut c = [0.0; 3];
    for &i in face {
        for k in 0..3 {
            c[k] += points[i][k] / n;
        }
    }
    let mut s = [0.0; 3];
    for i in 0..face.len() {
        let (a, b) = (points[face[i]], points[face[(i + 1) % face.len()]]);
        let x = cross(sub(a, c), sub(b, c));
        for k in 0..3 {
            s[k] += 0.5 * x[k];
        }
    }
    (c, s)
}

struct Geometry {
    centres: Vec<V3>,
    volumes: Vec<f64>,
    /// Area vector of each face, pointing from its owner outward.
    areas: Vec<V3>,
    /// For each cell, its neighbouring cells.
    adjacent: Vec<Vec<usize>>,
}

fn geometry(mesh: &ExportMesh) -> Geometry {
    let n_cells = mesh.cell_count();
    let mut face_c = Vec::with_capacity(mesh.faces.len());
    let mut areas = Vec::with_capacity(mesh.faces.len());
    let mut sum = vec![[0.0; 3]; n_cells];
    let mut count = vec![0.0; n_cells];
    for (f, face) in mesh.faces.iter().enumerate() {
        let (c, s) = face_geometry(&mesh.points, face);
        face_c.push(c);
        areas.push(s);
        let mut add = |cell: usize| {
            for k in 0..3 {
                sum[cell][k] += c[k];
            }
            count[cell] += 1.0;
        };
        add(mesh.owner[f]);
        if let Some(&n) = mesh.neighbour.get(f) {
            add(n);
        }
    }
    let centres: Vec<V3> = sum
        .iter()
        .zip(&count)
        .map(|(s, &n)| {
            let n = f64::max(n, 1.0);
            [s[0] / n, s[1] / n, s[2] / n]
        })
        .collect();
    // Make every area vector point out of its owner, whatever the winding in the file.
    for (f, s) in areas.iter_mut().enumerate() {
        if dot(*s, sub(face_c[f], centres[mesh.owner[f]])) < 0.0 {
            *s = [-s[0], -s[1], -s[2]];
        }
    }
    let mut volumes = vec![0.0; n_cells];
    let mut adjacent = vec![Vec::new(); n_cells];
    for f in 0..mesh.faces.len() {
        let o = mesh.owner[f];
        volumes[o] += dot(face_c[f], areas[f]) / 3.0;
        if let Some(&n) = mesh.neighbour.get(f) {
            volumes[n] -= dot(face_c[f], areas[f]) / 3.0;
            adjacent[o].push(n);
            adjacent[n].push(o);
        }
    }
    Geometry {
        centres,
        volumes,
        areas,
        adjacent,
    }
}

/// The Green-Gauss gradient of a cell field (face values: the mean of the two cells; a
/// boundary face takes its owner's value).
#[allow(clippy::needless_range_loop)]
fn gradient(mesh: &ExportMesh, g: &Geometry, field: &[f64]) -> Vec<V3> {
    let mut grad = vec![[0.0; 3]; field.len()];
    for f in 0..mesh.faces.len() {
        let o = mesh.owner[f];
        match mesh.neighbour.get(f) {
            Some(&n) => {
                let v = 0.5 * (field[o] + field[n]);
                for k in 0..3 {
                    grad[o][k] += v * g.areas[f][k];
                    grad[n][k] -= v * g.areas[f][k];
                }
            }
            None => {
                for k in 0..3 {
                    grad[o][k] += field[o] * g.areas[f][k];
                }
            }
        }
    }
    for (c, gr) in grad.iter_mut().enumerate() {
        let v = g.volumes[c].abs().max(f64::MIN_POSITIVE);
        for item in gr.iter_mut() {
            *item /= v;
        }
    }
    grad
}

/// Walks from `start` along `direction` through the cell neighbours for as long as the gradient
/// stays at least `floor`, up to 16 cells, and returns the cell reached.
fn walk(g: &Geometry, grad_mag: &[f64], floor: f64, start: usize, direction: V3) -> usize {
    let mut at = start;
    for _ in 0..16 {
        let best = g.adjacent[at]
            .iter()
            .filter_map(|&n| {
                let d = sub(g.centres[n], g.centres[at]);
                let len = norm(d);
                (len > 0.0).then(|| (n, dot(d, direction) / len))
            })
            .filter(|(_, along)| *along > 0.5)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((next, _)) = best else {
            return at;
        };
        at = next;
        if grad_mag[at] < floor {
            return at;
        }
    }
    at
}

fn centroid(points: &[V3; 3]) -> V3 {
    [
        (points[0][0] + points[1][0] + points[2][0]) / 3.0,
        (points[0][1] + points[1][1] + points[2][1]) / 3.0,
        (points[0][2] + points[1][2] + points[2][2]) / 3.0,
    ]
}

/// The unit normal of the plane that best fits the triangle centroids (weighted by area) in
/// `members`: the eigenvector of the smallest eigenvalue of their covariance.
fn plane_normal(centres: &[V3], areas: &[f64], members: &[usize]) -> V3 {
    let total: f64 = members.iter().map(|&i| areas[i]).sum();
    let mut mean = [0.0; 3];
    for &i in members {
        for k in 0..3 {
            mean[k] += centres[i][k] * areas[i] / total;
        }
    }
    let mut c = [[0.0; 3]; 3];
    for &i in members {
        let d = sub(centres[i], mean);
        for a in 0..3 {
            for b in 0..3 {
                c[a][b] += areas[i] * d[a] * d[b] / total;
            }
        }
    }
    smallest_eigenvector(c)
}

/// The eigenvector of the smallest eigenvalue of a symmetric 3 x 3 matrix (Jacobi rotations).
#[allow(clippy::needless_range_loop)]
fn smallest_eigenvector(mut a: [[f64; 3]; 3]) -> V3 {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..30 {
        let (mut p, mut q, mut big) = (0, 1, 0.0);
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if a[i][j].abs() > big {
                (p, q, big) = (i, j, a[i][j].abs());
            }
        }
        if big < 1e-300 {
            break;
        }
        let theta = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
        let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
        let (c, s) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
        for k in 0..3 {
            let (akp, akq) = (a[k][p], a[k][q]);
            a[k][p] = c * akp - s * akq;
            a[k][q] = s * akp + c * akq;
        }
        for k in 0..3 {
            let (apk, aqk) = (a[p][k], a[q][k]);
            a[p][k] = c * apk - s * aqk;
            a[q][k] = s * apk + c * aqk;
        }
        for row in v.iter_mut() {
            let (vp, vq) = (row[p], row[q]);
            row[p] = c * vp - s * vq;
            row[q] = s * vp + c * vq;
        }
    }
    let smallest = (0..3)
        .min_by(|&i, &j| a[i][i].total_cmp(&a[j][j]))
        .unwrap_or(0);
    [v[0][smallest], v[1][smallest], v[2][smallest]]
}

/// Each triangle's local surface normal: a plane fitted through the triangles within about
/// three triangle sizes of it (found with a grid of that cell size).
fn local_normals(triangles: &[ShockTriangle]) -> Vec<V3> {
    let centres: Vec<V3> = triangles.iter().map(|t| centroid(&t.points)).collect();
    let areas: Vec<f64> = triangles.iter().map(|t| t.area_m2.max(1e-300)).collect();
    let mean_area = areas.iter().sum::<f64>() / areas.len().max(1) as f64;
    let radius = 3.0 * (2.0 * mean_area).sqrt();
    let key = |p: V3| -> [i64; 3] {
        [
            (p[0] / radius).floor() as i64,
            (p[1] / radius).floor() as i64,
            (p[2] / radius).floor() as i64,
        ]
    };
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> =
        std::collections::HashMap::new();
    for (i, c) in centres.iter().enumerate() {
        grid.entry(key(*c)).or_default().push(i);
    }
    centres
        .iter()
        .map(|c| {
            let k = key(*c);
            let mut members = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                            members.extend(
                                list.iter()
                                    .copied()
                                    .filter(|&i| norm(sub(centres[i], *c)) <= radius),
                            );
                        }
                    }
                }
            }
            if members.len() < 3 {
                [0.0, 0.0, 1.0]
            } else {
                plane_normal(&centres, &areas, &members)
            }
        })
        .collect()
}

/// The angle below which half the sheet's area lies.
fn weighted_median(triangles: &[ShockTriangle]) -> f64 {
    let mut by_angle: Vec<(f64, f64)> =
        triangles.iter().map(|t| (t.angle_deg, t.area_m2)).collect();
    by_angle.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = by_angle.iter().map(|a| a.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    for (angle, area) in &by_angle {
        acc += area;
        if acc >= half {
            return *angle;
        }
    }
    by_angle.last().map_or(0.0, |a| a.0)
}

/// Finds the shock surface of a solved compressible case: `p`, `u` and `sound_speed` hold one
/// value per cell.
#[allow(clippy::needless_range_loop)]
pub fn detect_shock_surface(
    mesh: &ExportMesh,
    p: &[f64],
    u: &[V3],
    sound_speed: &[f64],
    options: ShockOptions,
) -> Result<ShockSurface, String> {
    mesh.check()?;
    let n = mesh.cell_count();
    if p.len() != n || u.len() != n || sound_speed.len() != n || n == 0 {
        return Err(format!(
            "The mesh has {n} cells but the fields have {}, {} and {} values. Reload the results \
             so the mesh and the fields match.",
            p.len(),
            u.len(),
            sound_speed.len()
        ));
    }
    let g = geometry(mesh);
    let grad = gradient(mesh, &g, p);
    let mag: Vec<f64> = grad.iter().map(|v| norm(*v)).collect();
    let top = mag.iter().copied().fold(0.0, f64::max);
    if top <= 0.0 {
        return Err("The pressure is uniform, so there is no shock. Look at a later time.".into());
    }
    let strong = options.strength_fraction.clamp(0.01, 0.9) * top;
    let die_away = 0.05 * top;
    let normal_mach: Vec<f64> = (0..n)
        .map(|c| {
            if mag[c] > 0.0 && sound_speed[c] > 0.0 {
                dot(u[c], grad[c]) / (sound_speed[c] * mag[c])
            } else {
                0.0
            }
        })
        .collect();
    let points = cell_to_point(mesh, &normal_mach);
    let iso = iso_surface(mesh, &points, 1.0)?;
    let mut triangles = Vec::new();
    let mut upstream: Vec<V3> = Vec::new();
    for t in iso.triangles.iter().filter(|t| mag[t.cell] >= strong) {
        let c = t.cell;
        let along = [
            grad[c][0] / mag[c],
            grad[c][1] / mag[c],
            grad[c][2] / mag[c],
        ];
        let down = walk(&g, &mag, die_away, c, along);
        let up = walk(&g, &mag, die_away, c, [-along[0], -along[1], -along[2]]);
        let ratio = if p[up] > 0.0 { p[down] / p[up] } else { 1.0 };
        // A shock compresses the flow: a surface where the pressure falls along the flow (an
        // expansion at a throat or a nozzle lip) is not one.
        if ratio <= 1.02 {
            continue;
        }
        upstream.push(u[up]);
        triangles.push(ShockTriangle {
            points: t.points,
            pressure_ratio: ratio,
            angle_deg: 90.0,
            area_m2: t.area(),
        });
    }
    // The angle comes from the sheet itself, not from the cell gradients: a central-difference
    // gradient across a layer only a few cells thick is biased toward the grid axes (about two
    // degrees at 32 degrees on a Cartesian mesh), while a plane fitted through the neighbouring
    // triangles is not.
    let normals = local_normals(&triangles);
    for ((t, n), flow) in triangles.iter_mut().zip(&normals).zip(&upstream) {
        let speed = norm(*flow);
        t.angle_deg = if speed > 0.0 {
            (dot(*n, *flow) / speed)
                .abs()
                .clamp(0.0, 1.0)
                .asin()
                .to_degrees()
        } else {
            90.0
        };
    }
    let area: f64 = triangles.iter().map(|t| t.area_m2).sum();
    if triangles.is_empty() || area <= 0.0 {
        return Err(
            "No shock was found: nowhere does the flow cross a strong pressure gradient at the \
             speed of sound. The case may have no shock yet; look at a later time, or lower the \
             shock threshold."
                .into(),
        );
    }
    let weighted = |f: &dyn Fn(&ShockTriangle) -> f64| {
        triangles.iter().map(|t| f(t) * t.area_m2).sum::<f64>() / area
    };
    let mut centroid = [0.0; 3];
    for t in &triangles {
        for k in 0..3 {
            centroid[k] +=
                (t.points[0][k] + t.points[1][k] + t.points[2][k]) / 3.0 * t.area_m2 / area;
        }
    }
    Ok(ShockSurface {
        area_m2: area,
        mean_pressure_ratio: weighted(&|t| t.pressure_ratio),
        max_pressure_ratio: triangles
            .iter()
            .map(|t| t.pressure_ratio)
            .fold(1.0, f64::max),
        angle_deg: weighted_median(&triangles),
        centroid,
        triangles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of `nx * ny * 1` cubic cells of size `h`, as OpenFOAM numbers its faces: internal
    /// faces (x then y), then the boundary faces.
    pub(crate) fn grid(nx: usize, ny: usize, h: f64) -> ExportMesh {
        let pid = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
        let mut points = Vec::new();
        for k in 0..2 {
            for j in 0..=ny {
                for i in 0..=nx {
                    points.push([i as f64 * h, j as f64 * h, k as f64 * h]);
                }
            }
        }
        let cell = |i: usize, j: usize| j * nx + i;
        let (mut faces, mut owner, mut neighbour) = (Vec::new(), Vec::new(), Vec::new());
        for j in 0..ny {
            for i in 1..nx {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i, j + 1, 0),
                    pid(i, j + 1, 1),
                    pid(i, j, 1),
                ]);
                owner.push(cell(i - 1, j));
                neighbour.push(cell(i, j));
            }
        }
        for j in 1..ny {
            for i in 0..nx {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i + 1, j, 0),
                    pid(i + 1, j, 1),
                    pid(i, j, 1),
                ]);
                owner.push(cell(i, j - 1));
                neighbour.push(cell(i, j));
            }
        }
        for j in 0..ny {
            for (i, o) in [(0, 0), (nx, nx - 1)] {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i, j + 1, 0),
                    pid(i, j + 1, 1),
                    pid(i, j, 1),
                ]);
                owner.push(cell(o, j));
            }
        }
        for i in 0..nx {
            for (j, o) in [(0, 0), (ny, ny - 1)] {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i + 1, j, 0),
                    pid(i + 1, j, 1),
                    pid(i, j, 1),
                ]);
                owner.push(cell(i, o));
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                faces.push(vec![
                    pid(i, j, 0),
                    pid(i + 1, j, 0),
                    pid(i + 1, j + 1, 0),
                    pid(i, j + 1, 0),
                ]);
                owner.push(cell(i, j));
                faces.push(vec![
                    pid(i, j, 1),
                    pid(i + 1, j, 1),
                    pid(i + 1, j + 1, 1),
                    pid(i, j + 1, 1),
                ]);
                owner.push(cell(i, j));
            }
        }
        ExportMesh {
            points,
            faces,
            owner,
            neighbour,
        }
    }

    /// A smeared oblique shock (angle `beta` to the flow, three cells thick) in a Mach 3 stream:
    /// pressure `ratio` times the freestream behind it, velocity normal to the shock going from
    /// 3 sin(beta) (supersonic) to 0.62 (subsonic) through the layer, sound speed 1.
    fn synthetic(beta_deg: f64, ratio: f64) -> (ExportMesh, Vec<f64>, Vec<V3>, Vec<f64>) {
        let (nx, ny, h) = (120, 70, 1.0);
        let mesh = grid(nx, ny, h);
        let b = beta_deg.to_radians();
        // The shock line: y = tan(beta) (x - 20). Downstream (high pressure) is below it.
        let normal_down = [b.sin(), -b.cos(), 0.0];
        let tangent = [b.cos(), b.sin(), 0.0];
        let (mut p, mut u) = (Vec::new(), Vec::new());
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = ((i as f64 + 0.5) * h, (j as f64 + 0.5) * h);
                // Signed distance below the shock line, positive downstream.
                let d = ((x - 20.0) * b.sin() - y * b.cos()).max(-1e9) * 1.0;
                let f = (d / (3.0 * h) + 0.5).clamp(0.0, 1.0);
                let f = f * f * (3.0 - 2.0 * f);
                p.push(1.0 + (ratio - 1.0) * f);
                let un = 3.0 * b.sin() + (0.62 - 3.0 * b.sin()) * f;
                let ut = 3.0 * b.cos();
                u.push([
                    ut * tangent[0] + un * normal_down[0],
                    ut * tangent[1] + un * normal_down[1],
                    0.0,
                ]);
            }
        }
        let c = vec![1.0; nx * ny];
        (mesh, p, u, c)
    }

    #[test]
    fn adv_06_a_synthetic_oblique_shock_is_found_at_its_angle_and_strength() {
        let (mesh, p, u, c) = synthetic(32.24, 2.822);
        let shock = detect_shock_surface(&mesh, &p, &u, &c, ShockOptions::default()).unwrap();
        assert!(
            (shock.angle_deg - 32.24).abs() < 1.0,
            "angle {}",
            shock.angle_deg
        );
        assert!(
            (shock.mean_pressure_ratio / 2.822 - 1.0).abs() < 0.05,
            "ratio {}",
            shock.mean_pressure_ratio
        );
        // The sheet follows the line: its centroid lies on y = tan(beta) (x - 20).
        let [x, y, _] = shock.centroid;
        let line = 32.24_f64.to_radians().tan() * (x - 20.0);
        assert!(
            (y - line).abs() < 3.0,
            "centroid ({x}, {y}) off the line {line}"
        );
        assert!(shock.area_m2 > 50.0);
    }

    #[test]
    fn adv_06_a_uniform_flow_has_no_shock_and_says_why() {
        let mesh = grid(10, 10, 1.0);
        let n = 100;
        let e = detect_shock_surface(
            &mesh,
            &vec![1.0; n],
            &vec![[3.0, 0.0, 0.0]; n],
            &vec![1.0; n],
            ShockOptions::default(),
        )
        .unwrap_err();
        assert!(e.contains("no shock") && e.contains("later time"), "{e}");
    }

    #[test]
    fn adv_06_a_field_of_the_wrong_length_names_the_fix() {
        let mesh = grid(4, 4, 1.0);
        let e = detect_shock_surface(&mesh, &[1.0], &[[0.0; 3]], &[1.0], ShockOptions::default())
            .unwrap_err();
        assert!(e.contains("Reload the results"));
    }
}
