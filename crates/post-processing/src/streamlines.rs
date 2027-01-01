//! PST-03: streamlines. Curves that follow a velocity field from seed points.
//!
//! The velocity at a mesh point is the cell-to-point average of the cell vectors. Space is
//! split into tetrahedra exactly as for iso-surfaces (cell centre, face centre, one face
//! edge); inside a tetrahedron the velocity is interpolated barycentrically from its four
//! corners, the centres carrying the mean of their points' velocities. A position is located
//! by trying the previous cell, then its face neighbours, then a uniform grid of cell bounding
//! boxes. Integration is classical RK4 with a step of 0.2 of the local cell length (the cube
//! root of the cell volume). A step that would leave the mesh is cut by bisection so the line
//! ends on the boundary. Seeds are integrated forward, backward, or both (ParaView's default).

use crate::contours::cell_to_point;
use crate::vtk_export::ExportMesh;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add_scaled(a: V3, b: V3, s: f64) -> V3 {
    [a[0] + s * b[0], a[1] + s * b[1], a[2] + s * b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn mean_of(items: &[(V3, V3)]) -> (V3, V3) {
    let n = items.len() as f64;
    let (mut p, mut u) = ([0.0; 3], [0.0; 3]);
    for (q, w) in items {
        for k in 0..3 {
            p[k] += q[k] / n;
            u[k] += w[k] / n;
        }
    }
    (p, u)
}

/// Why a streamline stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    /// The seed is not inside any cell: the line has no points.
    SeedOutside,
    /// The line reached the mesh boundary.
    LeftMesh,
    /// `max_steps` was reached.
    MaxSteps,
    /// The speed fell below 1e-12 of the largest speed in the field.
    Stalled,
}

impl StopReason {
    pub fn label(self) -> &'static str {
        match self {
            StopReason::SeedOutside => {
                ui_text::tr!("post_processing.streamlines.seed_outside_the_mesh")
            }
            StopReason::LeftMesh => ui_text::tr!("post_processing.streamlines.left_the_mesh"),
            StopReason::MaxSteps => {
                ui_text::tr!("post_processing.streamlines.reached_the_step_limit")
            }
            StopReason::Stalled => ui_text::tr!("post_processing.streamlines.velocity_vanished"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamlineOptions {
    /// The step limit for each direction.
    pub max_steps: usize,
    pub direction: Direction,
}

impl Default for StreamlineOptions {
    fn default() -> Self {
        Self {
            max_steps: 2000,
            direction: Direction::Both,
        }
    }
}

/// One streamline, ordered from its backward end to its forward end.
#[derive(Clone, Debug, PartialEq)]
pub struct Streamline {
    pub seed: V3,
    pub points: Vec<V3>,
    /// The speed (velocity magnitude) at each point.
    pub speeds: Vec<f64>,
    /// The mesh cell holding each point.
    pub cells: Vec<usize>,
    /// Why the forward end stopped (the backward end's reason when only going backward).
    pub stop: StopReason,
}

impl Streamline {
    /// The polyline length.
    pub fn length(&self) -> f64 {
        self.points.windows(2).map(|w| norm(sub(w[1], w[0]))).sum()
    }
}

/// `n` evenly spaced seeds from `a` to `b`, both ends included; one seed is just `a`, none is
/// empty.
pub fn seed_line(a: V3, b: V3, n: usize) -> Vec<V3> {
    match n {
        0 => Vec::new(),
        1 => vec![a],
        _ => crate::line_plot::line_points(a, b, n),
    }
}

/// The mesh prepared for locating positions and interpolating the velocity.
pub struct StreamlineField<'a> {
    mesh: &'a ExportMesh,
    point_velocity: Vec<V3>,
    cell_faces: Vec<Vec<usize>>,
    cell_centre: Vec<(V3, V3)>,
    cell_length: Vec<f64>,
    cell_neighbours: Vec<Vec<usize>>,
    grid_min: V3,
    grid_cell: V3,
    grid_n: [usize; 3],
    buckets: Vec<Vec<u32>>,
    max_speed: f64,
}

const BARY_TOL: f64 = 1e-10;

impl<'a> StreamlineField<'a> {
    pub fn new(mesh: &'a ExportMesh, cell_vectors: &[V3]) -> Result<Self, String> {
        let n_cells = mesh.cell_count();
        if cell_vectors.len() < n_cells {
            return Err(ui_text::tr!(
                "post_processing.streamlines.the_vector_field_has_cell_values",
                cell_vectors = cell_vectors.len(),
                n_cells = n_cells
            ));
        }
        let mut point_velocity = vec![[0.0; 3]; mesh.points.len()];
        for k in 0..3 {
            let comp: Vec<f64> = cell_vectors[..n_cells].iter().map(|v| v[k]).collect();
            let at_points = cell_to_point(mesh, &comp);
            if at_points.len() != mesh.points.len() {
                return Err(ui_text::tr!(
                    "post_processing.streamlines.the_mesh_and_the_results_do"
                )
                .to_string());
            }
            for (pv, value) in point_velocity.iter_mut().zip(at_points) {
                pv[k] = value;
            }
        }
        let mut cell_faces: Vec<Vec<usize>> = vec![Vec::new(); n_cells];
        let mut cell_neighbours: Vec<Vec<usize>> = vec![Vec::new(); n_cells];
        for (f, &o) in mesh.owner.iter().enumerate() {
            cell_faces[o].push(f);
        }
        for (f, &n) in mesh.neighbour.iter().enumerate() {
            cell_faces[n].push(f);
            let o = mesh.owner[f];
            cell_neighbours[o].push(n);
            cell_neighbours[n].push(o);
        }
        let mut field = Self {
            mesh,
            point_velocity,
            cell_faces,
            cell_centre: Vec::new(),
            cell_length: Vec::new(),
            cell_neighbours,
            grid_min: [0.0; 3],
            grid_cell: [1.0; 3],
            grid_n: [1; 3],
            buckets: Vec::new(),
            max_speed: cell_vectors[..n_cells]
                .iter()
                .map(|v| norm(*v))
                .fold(0.0, f64::max),
        };
        field.build_cells();
        field.build_grid();
        Ok(field)
    }

    fn vertex(&self, i: usize) -> (V3, V3) {
        (self.mesh.points[i], self.point_velocity[i])
    }

    fn cell_points(&self, cell: usize) -> Vec<usize> {
        let mut ids: Vec<usize> = self.cell_faces[cell]
            .iter()
            .flat_map(|&f| self.mesh.faces[f].iter().copied())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    fn build_cells(&mut self) {
        let n = self.cell_faces.len();
        let mut centres = Vec::with_capacity(n);
        let mut lengths = Vec::with_capacity(n);
        for cell in 0..n {
            let corners: Vec<(V3, V3)> = self
                .cell_points(cell)
                .into_iter()
                .map(|i| self.vertex(i))
                .collect();
            let centre = if corners.is_empty() {
                ([0.0; 3], [0.0; 3])
            } else {
                mean_of(&corners)
            };
            centres.push(centre);
            let mut volume = 0.0;
            self.for_each_tet(cell, centre, |t| {
                volume += (dot(
                    sub(t[1].0, t[0].0),
                    cross(sub(t[2].0, t[0].0), sub(t[3].0, t[0].0)),
                ) / 6.0)
                    .abs();
                false
            });
            lengths.push(volume.cbrt());
        }
        self.cell_centre = centres;
        self.cell_length = lengths;
    }

    /// Calls `visit` with each tetrahedron of `cell` until it returns true.
    fn for_each_tet(
        &self,
        cell: usize,
        centre: (V3, V3),
        mut visit: impl FnMut([(V3, V3); 4]) -> bool,
    ) -> bool {
        for &f in &self.cell_faces[cell] {
            let face = &self.mesh.faces[f];
            if face.len() < 3 {
                continue;
            }
            let fv: Vec<(V3, V3)> = face.iter().map(|&i| self.vertex(i)).collect();
            let fc = mean_of(&fv);
            for k in 0..fv.len() {
                if visit([centre, fc, fv[k], fv[(k + 1) % fv.len()]]) {
                    return true;
                }
            }
        }
        false
    }

    fn build_grid(&mut self) {
        let pts = &self.mesh.points;
        if pts.is_empty() {
            return;
        }
        let (mut lo, mut hi) = (pts[0], pts[0]);
        for p in pts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let per_axis = ((self.cell_faces.len() as f64).cbrt().ceil() as usize).clamp(1, 64);
        let mut n = [per_axis; 3];
        let mut size = [1.0; 3];
        for k in 0..3 {
            let extent = hi[k] - lo[k];
            if extent <= 0.0 {
                n[k] = 1;
                size[k] = 1.0;
            } else {
                size[k] = extent / n[k] as f64;
            }
        }
        self.grid_min = lo;
        self.grid_cell = size;
        self.grid_n = n;
        self.buckets = vec![Vec::new(); n[0] * n[1] * n[2]];
        for cell in 0..self.cell_faces.len() {
            let ids = self.cell_points(cell);
            if ids.is_empty() {
                continue;
            }
            let (mut clo, mut chi) = (pts[ids[0]], pts[ids[0]]);
            for &i in &ids {
                for k in 0..3 {
                    clo[k] = clo[k].min(pts[i][k]);
                    chi[k] = chi[k].max(pts[i][k]);
                }
            }
            let (a, b) = (self.bucket_of(clo), self.bucket_of(chi));
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        let idx = self.bucket_index([x, y, z]);
                        self.buckets[idx].push(cell as u32);
                    }
                }
            }
        }
    }

    fn bucket_of(&self, p: V3) -> [usize; 3] {
        let mut b = [0; 3];
        for k in 0..3 {
            let t = ((p[k] - self.grid_min[k]) / self.grid_cell[k]).floor();
            b[k] = if t.is_finite() && t > 0.0 {
                (t as usize).min(self.grid_n[k] - 1)
            } else {
                0
            };
        }
        b
    }

    fn bucket_index(&self, b: [usize; 3]) -> usize {
        (b[2] * self.grid_n[1] + b[1]) * self.grid_n[0] + b[0]
    }

    /// The velocity at `p` if it lies in `cell`.
    fn velocity_in_cell(&self, cell: usize, p: V3) -> Option<V3> {
        let centre = self.cell_centre[cell];
        let mut found = None;
        self.for_each_tet(cell, centre, |t| {
            let (a, b, c, d) = (t[0].0, t[1].0, t[2].0, t[3].0);
            let vol = dot(sub(b, a), cross(sub(c, a), sub(d, a)));
            if vol.abs() < 1e-300 {
                return false;
            }
            let w1 = dot(sub(p, a), cross(sub(c, a), sub(d, a))) / vol;
            let w2 = dot(sub(b, a), cross(sub(p, a), sub(d, a))) / vol;
            let w3 = dot(sub(b, a), cross(sub(c, a), sub(p, a))) / vol;
            let w0 = 1.0 - w1 - w2 - w3;
            if w0.min(w1).min(w2).min(w3) < -BARY_TOL {
                return false;
            }
            let w = [w0, w1, w2, w3];
            let mut u = [0.0; 3];
            for (wi, vertex) in w.iter().zip(t.iter()) {
                u = add_scaled(u, vertex.1, *wi);
            }
            found = Some(u);
            true
        });
        found
    }

    /// The cell holding `p` and the velocity there. `hint` is tried first, then its neighbours,
    /// then every cell whose bounding-box bucket holds `p`.
    pub fn sample(&self, p: V3, hint: Option<usize>) -> Option<(usize, V3)> {
        if self.cell_faces.is_empty() {
            return None;
        }
        if let Some(h) = hint.filter(|&h| h < self.cell_faces.len()) {
            if let Some(u) = self.velocity_in_cell(h, p) {
                return Some((h, u));
            }
            for &n in &self.cell_neighbours[h] {
                if let Some(u) = self.velocity_in_cell(n, p) {
                    return Some((n, u));
                }
            }
        }
        let t = [
            (p[0] - self.grid_min[0]) / self.grid_cell[0],
            (p[1] - self.grid_min[1]) / self.grid_cell[1],
            (p[2] - self.grid_min[2]) / self.grid_cell[2],
        ];
        for (tk, &n) in t.iter().zip(self.grid_n.iter()) {
            if !(*tk >= -1e-6 && *tk <= n as f64 + 1e-6) {
                return None;
            }
        }
        let b = self.bucket_of(p);
        self.buckets[self.bucket_index(b)].iter().find_map(|&c| {
            self.velocity_in_cell(c as usize, p)
                .map(|u| (c as usize, u))
        })
    }

    fn rk4(&self, p: V3, k1: V3, h: f64, sign: f64, hint: usize) -> Option<V3> {
        let v = |q: V3| {
            self.sample(q, Some(hint))
                .map(|(_, u)| [sign * u[0], sign * u[1], sign * u[2]])
        };
        let k1 = [sign * k1[0], sign * k1[1], sign * k1[2]];
        let k2 = v(add_scaled(p, k1, h / 2.0))?;
        let k3 = v(add_scaled(p, k2, h / 2.0))?;
        let k4 = v(add_scaled(p, k3, h))?;
        let mut out = p;
        for k in 0..3 {
            out[k] += h / 6.0 * (k1[k] + 2.0 * k2[k] + 2.0 * k3[k] + k4[k]);
        }
        Some(out)
    }

    /// Integrates one direction from `seed`, which must be inside. Returns the points after the
    /// seed (each with speed and cell) and why it stopped.
    fn trace(
        &self,
        seed: V3,
        seed_cell: usize,
        sign: f64,
        max_steps: usize,
    ) -> (Vec<(V3, f64, usize)>, StopReason) {
        let mut out = Vec::new();
        let (mut p, mut cell) = (seed, seed_cell);
        let stall = 1e-12 * self.max_speed;
        for _ in 0..max_steps {
            let Some((c, u)) = self.sample(p, Some(cell)) else {
                return (out, StopReason::LeftMesh);
            };
            cell = c;
            let speed = norm(u);
            if speed <= stall {
                return (out, StopReason::Stalled);
            }
            let h = 0.2 * self.cell_length[cell];
            if h <= 0.0 || !h.is_finite() {
                return (out, StopReason::Stalled);
            }
            if let Some(next) = self.rk4(p, u, h, sign, cell) {
                p = next;
                match self.sample(p, Some(cell)) {
                    Some((c2, u2)) => {
                        cell = c2;
                        out.push((p, norm(u2), cell));
                    }
                    None => return (out, StopReason::LeftMesh),
                }
            } else {
                // Bisect for the longest step that stays inside, then stop on the boundary.
                let (mut lo, mut hi) = (0.0, h);
                let mut best = None;
                for _ in 0..42 {
                    let mid = 0.5 * (lo + hi);
                    match self.rk4(p, u, mid, sign, cell) {
                        Some(q) => {
                            lo = mid;
                            best = Some(q);
                        }
                        None => hi = mid,
                    }
                }
                if let Some(q) = best {
                    let (c2, u2) = self.sample(q, Some(cell)).unwrap_or((cell, u));
                    out.push((q, norm(u2), c2));
                }
                return (out, StopReason::LeftMesh);
            }
        }
        (out, StopReason::MaxSteps)
    }

    pub fn line_from(&self, seed: V3, opts: &StreamlineOptions) -> Streamline {
        let Some((cell, u)) = self.sample(seed, None) else {
            return Streamline {
                seed,
                points: Vec::new(),
                speeds: Vec::new(),
                cells: Vec::new(),
                stop: StopReason::SeedOutside,
            };
        };
        let mut back = Vec::new();
        let mut stop = StopReason::Stalled;
        if opts.direction != Direction::Forward {
            let (b, s) = self.trace(seed, cell, -1.0, opts.max_steps);
            back = b;
            stop = s;
        }
        let mut forward = Vec::new();
        if opts.direction != Direction::Backward {
            let (f, s) = self.trace(seed, cell, 1.0, opts.max_steps);
            forward = f;
            stop = s;
        }
        let mut points = Vec::new();
        let mut speeds = Vec::new();
        let mut cells = Vec::new();
        for (p, s, c) in back.into_iter().rev() {
            points.push(p);
            speeds.push(s);
            cells.push(c);
        }
        points.push(seed);
        speeds.push(norm(u));
        cells.push(cell);
        for (p, s, c) in forward {
            points.push(p);
            speeds.push(s);
            cells.push(c);
        }
        Streamline {
            seed,
            points,
            speeds,
            cells,
            stop,
        }
    }

    /// The mean cell length scale (cube root of the cell volume).
    pub fn mean_cell_length(&self) -> f64 {
        if self.cell_length.is_empty() {
            0.0
        } else {
            self.cell_length.iter().sum::<f64>() / self.cell_length.len() as f64
        }
    }
}

/// Streamlines of the cell vector field `cell_vectors` from every seed. A seed outside the mesh
/// gives a line with no points and `StopReason::SeedOutside`, not an error.
pub fn streamlines(
    mesh: &ExportMesh,
    cell_vectors: &[V3],
    seeds: &[V3],
    opts: &StreamlineOptions,
) -> Result<Vec<Streamline>, String> {
    let field = StreamlineField::new(mesh, cell_vectors)?;
    Ok(seeds.iter().map(|&s| field.line_from(s, opts)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `nx` x `ny` x `nz` grid of hex cells of edge `h`, origin at 0.
    fn grid(nx: usize, ny: usize, nz: usize, h: f64, origin: [f64; 3]) -> ExportMesh {
        let id = |i: usize, j: usize, k: usize| (k * (ny + 1) + j) * (nx + 1) + i;
        let mut points = Vec::new();
        for k in 0..=nz {
            for j in 0..=ny {
                for i in 0..=nx {
                    points.push([
                        origin[0] + i as f64 * h,
                        origin[1] + j as f64 * h,
                        origin[2] + k as f64 * h,
                    ]);
                }
            }
        }
        let mut seen: std::collections::BTreeMap<Vec<usize>, usize> = Default::default();
        let (mut faces, mut owner, mut neighbour_of) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let cell = (k * ny + j) * nx + i;
                    let c = |a: usize, b: usize, d: usize| id(i + a, j + b, k + d);
                    let quads = [
                        [c(0, 0, 0), c(1, 0, 0), c(1, 1, 0), c(0, 1, 0)],
                        [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)],
                        [c(0, 0, 0), c(1, 0, 0), c(1, 0, 1), c(0, 0, 1)],
                        [c(0, 1, 0), c(1, 1, 0), c(1, 1, 1), c(0, 1, 1)],
                        [c(0, 0, 0), c(0, 1, 0), c(0, 1, 1), c(0, 0, 1)],
                        [c(1, 0, 0), c(1, 1, 0), c(1, 1, 1), c(1, 0, 1)],
                    ];
                    for q in quads {
                        let mut key = q.to_vec();
                        key.sort_unstable();
                        if let Some(&f) = seen.get(&key) {
                            neighbour_of[f] = Some(cell);
                        } else {
                            seen.insert(key, faces.len());
                            faces.push(q.to_vec());
                            owner.push(cell);
                            neighbour_of.push(None);
                        }
                    }
                }
            }
        }
        // Internal faces first, as OpenFOAM orders them.
        let mut order: Vec<usize> = (0..faces.len()).collect();
        order.sort_by_key(|&f| neighbour_of[f].is_none());
        let internal = order
            .iter()
            .take_while(|&&f| neighbour_of[f].is_some())
            .count();
        ExportMesh {
            points,
            faces: order.iter().map(|&f| faces[f].clone()).collect(),
            owner: order.iter().map(|&f| owner[f]).collect(),
            neighbour: order[..internal]
                .iter()
                .map(|&f| neighbour_of[f].unwrap())
                .collect(),
        }
    }

    #[test]
    fn test_uniform_velocity_gives_a_straight_line_across_the_domain() {
        let mesh = grid(8, 4, 3, 0.5, [0.0; 3]);
        let n = mesh.cell_count();
        let u = vec![[1.0, 0.0, 0.0]; n];
        let lines = streamlines(&mesh, &u, &[[2.0, 1.0, 0.75]], &Default::default()).unwrap();
        let line = &lines[0];
        assert_eq!(line.stop, StopReason::LeftMesh);
        assert!(
            (line.length() - 4.0).abs() / 4.0 < 1e-9,
            "length {}",
            line.length()
        );
        for p in &line.points {
            assert!((p[1] - 1.0).abs() < 1e-12 && (p[2] - 0.75).abs() < 1e-12);
        }
        assert!(line.points.first().unwrap()[0] < 1e-9);
        assert!(line.speeds.iter().all(|s| (s - 1.0).abs() < 1e-12));
        assert_eq!(line.points.len(), line.cells.len());
    }

    #[test]
    fn test_solid_body_rotation_keeps_the_radius() {
        let mesh = grid(20, 20, 2, 0.1, [-1.0, -1.0, 0.0]);
        let n = mesh.cell_count();
        let mut u = vec![[0.0; 3]; n];
        // Cell centres: mean of the cell's points.
        for (c, value) in u.iter_mut().enumerate() {
            let mut ids: Vec<usize> = (0..mesh.faces.len())
                .filter(|&f| mesh.owner[f] == c || mesh.neighbour.get(f) == Some(&c))
                .flat_map(|f| mesh.faces[f].clone())
                .collect();
            ids.sort_unstable();
            ids.dedup();
            let m = ids.len() as f64;
            let x: f64 = ids.iter().map(|&i| mesh.points[i][0]).sum::<f64>() / m;
            let y: f64 = ids.iter().map(|&i| mesh.points[i][1]).sum::<f64>() / m;
            *value = [-y, x, 0.0];
        }
        let r = 0.5;
        let opts = StreamlineOptions {
            max_steps: 340,
            direction: Direction::Forward,
        };
        let lines = streamlines(&mesh, &u, &[[r, 0.0, 0.1]], &opts).unwrap();
        let line = &lines[0];
        assert!(line.points.len() > 100, "{} points", line.points.len());
        for p in &line.points {
            let radius = (p[0] * p[0] + p[1] * p[1]).sqrt();
            assert!((radius - r).abs() / r < 0.01, "radius {radius}");
        }
        assert!(line.length() > 2.0 * std::f64::consts::PI * r * 0.95);
    }

    #[test]
    fn test_seed_outside_gives_an_empty_line() {
        let mesh = grid(2, 2, 2, 1.0, [0.0; 3]);
        let u = vec![[1.0, 0.0, 0.0]; mesh.cell_count()];
        let lines = streamlines(&mesh, &u, &[[5.0, 1.0, 1.0]], &Default::default()).unwrap();
        assert_eq!(lines[0].stop, StopReason::SeedOutside);
        assert!(lines[0].points.is_empty());
    }

    #[test]
    fn test_zero_velocity_stalls_at_the_seed() {
        let mesh = grid(2, 2, 2, 1.0, [0.0; 3]);
        let u = vec![[0.0; 3]; mesh.cell_count()];
        let lines = streamlines(&mesh, &u, &[[1.0, 1.0, 1.0]], &Default::default()).unwrap();
        assert_eq!(lines[0].stop, StopReason::Stalled);
        assert_eq!(lines[0].points, vec![[1.0, 1.0, 1.0]]);
    }

    #[test]
    fn test_seed_line_includes_both_ends() {
        let s = seed_line([0.0; 3], [1.0, 0.0, 0.0], 5);
        assert_eq!(s.len(), 5);
        assert_eq!(s[4], [1.0, 0.0, 0.0]);
    }

    #[test]
    fn test_short_vector_field_names_the_problem_and_fix() {
        let mesh = grid(2, 2, 2, 1.0, [0.0; 3]);
        let err = streamlines(&mesh, &[[0.0; 3]], &[], &Default::default()).unwrap_err();
        assert!(err.contains("Reload the case"), "{err}");
    }
}
