//! Surface wrap: replaces a surface `Repair` cannot close with a new, structurally-guaranteed
//! watertight surface built from a voxel band at the user's wrap resolution, and reports the
//! deviation of the wrapped surface from the original (and, separately, of the original from the
//! wrapped surface). TOR-01-puC1MPt / TOR-01-15Ha9W0.
//!
//! **Algorithm ("voxel band wrap").** With wrap resolution `h`, the surface is voxelised on an
//! internal grid of cubic cells of edge `s = h / 2.5`. A cell is *occupied* when all 8 of its
//! corners lie within `t = h - s/√2` of the original surface. The wrapped surface is the set of
//! quad faces (two triangles each) between an occupied and a non-occupied cell, with corners
//! welded by grid index — the boundary of a voxel set, which is always closed, so the watertight
//! check reports 0 open-edge loops for any input (including one `Repair` left open).
//!
//! **Interior fill (issue #44).** The band alone does not fill a body's core, so its boundary
//! was a double shell: the outer surface plus an inner one around a cavity (about twice the
//! triangles, and a material point in the core tested as outside). Before the surface is
//! extracted, every empty voxel the band encloses is filled (`InteriorGaps`), so only the outer
//! surface is emitted. Through-holes stay open, because their empty voxels reach the outside.
//!
//! Why these two constants (both directions of the deviation bound):
//! - *Wrapped → original ≤ h everywhere on the wrapped surface, not just at its vertices.* Every
//!   point of an emitted face lies within `s/√2` (half a face diagonal) of one of the face's 4
//!   corners, each within `t` of the original, and distance-to-a-set is 1-Lipschitz, so every
//!   face point is within `t + s/√2 = h`.
//! - *Every original point is enclosed by the band.* A cell the original surface passes through
//!   has every corner within its own diagonal `√3·s ≈ 0.693 h` of the surface, which is `≤ t ≈
//!   0.717 h`, so it is occupied — the band encloses the whole original surface and bridges any
//!   gap narrower than about `2t`.
//!
//! **Deviation report.** Both deviations are measured, not assumed, over dense samples of the
//! surface they start from — every vertex, points along every edge, and face-interior points on
//! a barycentric lattice whose spacing is `h / 16`. `wrapped_to_original` is the largest distance
//! from a wrapped-surface sample to the original surface, and is the bound (`<= h`) that
//! TOR-01-puC1MPt requires; `largest_deviation` is that value. `original_to_wrapped` is the
//! reverse, reported separately: it can exceed `h` where the original has walls buried inside
//! the wrapped solid (overlapping parts) or features the wrap bridged over, so it is shown
//! rather than bounded.
//!
//! **Performance.** Point-to-surface queries go through a uniform-grid triangle index
//! (`TriangleIndex`, cell size `h`), so a band query visits at most 27 grid cells instead of
//! every triangle; only grid cells next to the surface are voxelised, so the cost scales with
//! the surface area over `s²`, not the bounding-box volume over `s³`. The voxelisation and the
//! deviation sampling are split across the machine's threads, report progress, and stop
//! promptly when cancelled.

use crate::mesh::TriangleMesh;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Internal voxel edge as a fraction of the wrap resolution: `s = h / VOXELS_PER_RESOLUTION`.
pub const VOXELS_PER_RESOLUTION: f64 = 2.5;
/// Deviation-sampling spacing as a fraction of the wrap resolution: `h / SAMPLES_PER_RESOLUTION`.
pub const SAMPLES_PER_RESOLUTION: f64 = 16.0;
/// Above this many candidate voxels the wrap is refused (naming a coarser resolution as the fix)
/// rather than allowed to exhaust memory.
pub const MAX_CANDIDATE_VOXELS: u64 = 60_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrapError {
    /// TOR-01-15Ha9W0: `resolution` was zero, negative, or not a number.
    NonPositiveResolution,
    /// The caller's cancellation flag was set while the wrap was running.
    Cancelled,
    /// The resolution is so fine relative to the geometry that the voxel band would need more
    /// than `MAX_CANDIDATE_VOXELS` cells.
    TooFine { candidate_voxels: u64 },
    /// The mesh has no triangles to wrap.
    EmptyMesh,
}

impl std::fmt::Display for WrapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WrapError::NonPositiveResolution => {
                write!(
                    f,
                    "{}",
                    ui_text::tr!("geometry.wrap.the_wrap_resolution_must_be_greater")
                )
            }
            WrapError::Cancelled => write!(
                f,
                "{}",
                ui_text::tr!("geometry.wrap.the_wrap_was_cancelled")
            ),
            WrapError::TooFine { candidate_voxels } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "geometry.wrap.this_resolution_needs_about_voxels_more",
                    candidate_voxels = candidate_voxels,
                    MAX_CANDIDATE_VOXELS = MAX_CANDIDATE_VOXELS
                )
            ),
            WrapError::EmptyMesh => write!(
                f,
                "{}",
                ui_text::tr!("geometry.wrap.the_geometry_has_no_triangles")
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WrapReport {
    /// The largest deviation of the wrapped surface from the original, in the mesh's own length
    /// unit: `wrapped_to_original`, the value TOR-01-puC1MPt bounds by the wrap resolution.
    pub largest_deviation: f64,
    /// The largest distance from any sample of the wrapped surface to the original surface.
    #[serde(default)]
    pub wrapped_to_original: f64,
    /// The largest distance from any sample of the original surface to the wrapped surface:
    /// reported next to the bounded deviation, not bounded by it (buried or bridged original
    /// walls are farther than the wrap resolution from the one remaining surface).
    #[serde(default)]
    pub original_to_wrapped: f64,
    /// The wrapped surface's open-edge-loop count after wrapping — always 0 for a mesh this
    /// algorithm produced, but recomputed (not assumed) so a caller never trusts an unchecked
    /// claim.
    pub remaining_open_loops: usize,
}

/// Shared progress/cancellation between a background wrap and the screen that shows it.
#[derive(Debug, Default)]
pub struct WrapControl {
    /// Set by the caller to stop the wrap; checked between units of work.
    pub cancelled: AtomicBool,
    /// Progress in thousandths (0..=1000), updated as the wrap advances.
    pub progress_permille: AtomicU32,
}

impl WrapControl {
    pub fn progress_percent(&self) -> u32 {
        self.progress_permille.load(Ordering::Relaxed) / 10
    }
}

type V3 = [f64; 3];

fn sub(u: V3, v: V3) -> V3 {
    [u[0] - v[0], u[1] - v[1], u[2] - v[2]]
}
fn dot(u: V3, v: V3) -> f64 {
    u[0] * v[0] + u[1] * v[1] + u[2] * v[2]
}
fn add(u: V3, v: V3) -> V3 {
    [u[0] + v[0], u[1] + v[1], u[2] + v[2]]
}
fn scale(u: V3, s: f64) -> V3 {
    [u[0] * s, u[1] * s, u[2] * s]
}
fn norm(u: V3) -> f64 {
    dot(u, u).sqrt()
}

/// Closest distance from `p` to the triangle (`a`, `b`, `c`), via the closest-point-on-triangle
/// construction by Voronoi regions (Ericson, *Real-Time Collision Detection*, §5.1.5).
pub fn point_to_triangle_distance(p: V3, a: V3, b: V3, c: V3) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);

    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return norm(sub(p, a));
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return norm(sub(p, b));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return norm(sub(p, add(a, scale(ab, v))));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return norm(sub(p, c));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return norm(sub(p, add(a, scale(ac, w))));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return norm(sub(p, add(b, scale(sub(c, b), w))));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    norm(sub(p, add(a, add(scale(ab, v), scale(ac, w)))))
}

fn to64(v: [f32; 3]) -> V3 {
    [v[0] as f64, v[1] as f64, v[2] as f64]
}

type Cell = (i64, i64, i64);

/// A uniform-grid spatial index over a mesh's triangles: each triangle is listed in every grid
/// cell it touches, so a query only tests the triangles near the query point.
pub struct TriangleIndex {
    triangles: Vec<[V3; 3]>,
    origin: V3,
    cell: f64,
    buckets: HashMap<Cell, Vec<u32>>,
    /// The smallest and largest occupied cell index on each axis (bounds the ring search).
    key_min: [i64; 3],
    key_max: [i64; 3],
}

impl TriangleIndex {
    /// Indexes `mesh` on a grid of `cell`-sized cubes anchored at `origin`.
    pub fn new(mesh: &TriangleMesh, origin: V3, cell: f64) -> Self {
        let triangles: Vec<[V3; 3]> = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| to64(mesh.vertices[i as usize])))
            .collect();
        let mut buckets: HashMap<Cell, Vec<u32>> = HashMap::new();
        let half_diagonal = 0.5 * 3f64.sqrt() * cell * (1.0 + 1e-9);
        // Each triangle's cells are found by a flood fill from the cell of its first vertex
        // over the 26 neighbours, keeping cells whose centre is within half a cell diagonal of
        // the triangle (inside its box). Walking the triangle's whole box instead cost its
        // volume in cells: a long sliver lying along a diagonal at a fine cell size meant ~1e9
        // distance tests for a few thousand listed cells. The fill finds the same cells: every
        // point of the triangle lies in a listed cell (its centre is within half a diagonal),
        // those cells are connected as the triangle is, and any other listed cell is within
        // one cell on each axis of one of them.
        let cell_of = |v: V3| -> Cell {
            let k = |axis: usize| ((v[axis] - origin[axis]) / cell).floor() as i64;
            (k(0), k(1), k(2))
        };
        let mut seen: std::collections::HashSet<Cell> = std::collections::HashSet::new();
        let mut frontier: Vec<Cell> = Vec::new();
        for (ti, tri) in triangles.iter().enumerate() {
            let corners = tri.map(cell_of);
            let lo = [
                corners.iter().map(|c| c.0).min().unwrap_or(0),
                corners.iter().map(|c| c.1).min().unwrap_or(0),
                corners.iter().map(|c| c.2).min().unwrap_or(0),
            ];
            let hi = [
                corners.iter().map(|c| c.0).max().unwrap_or(0),
                corners.iter().map(|c| c.1).max().unwrap_or(0),
                corners.iter().map(|c| c.2).max().unwrap_or(0),
            ];
            seen.clear();
            frontier.clear();
            seen.insert(corners[0]);
            frontier.push(corners[0]);
            while let Some((i, j, k)) = frontier.pop() {
                let center = [
                    origin[0] + (i as f64 + 0.5) * cell,
                    origin[1] + (j as f64 + 0.5) * cell,
                    origin[2] + (k as f64 + 0.5) * cell,
                ];
                // A cell the triangle passes through has its centre within half a cell
                // diagonal of the triangle; listing exactly those cells (a superset of the
                // touched ones) keeps big triangles from flooding their whole box.
                if point_to_triangle_distance(center, tri[0], tri[1], tri[2]) > half_diagonal {
                    continue;
                }
                buckets.entry((i, j, k)).or_default().push(ti as u32);
                for di in -1..=1 {
                    for dj in -1..=1 {
                        for dk in -1..=1 {
                            let next = (i + di, j + dj, k + dk);
                            let inside = (lo[0]..=hi[0]).contains(&next.0)
                                && (lo[1]..=hi[1]).contains(&next.1)
                                && (lo[2]..=hi[2]).contains(&next.2);
                            if inside && seen.insert(next) {
                                frontier.push(next);
                            }
                        }
                    }
                }
            }
        }
        let mut key_min = [i64::MAX; 3];
        let mut key_max = [i64::MIN; 3];
        for key in buckets.keys() {
            let k = [key.0, key.1, key.2];
            for axis in 0..3 {
                key_min[axis] = key_min[axis].min(k[axis]);
                key_max[axis] = key_max[axis].max(k[axis]);
            }
        }
        Self {
            triangles,
            origin,
            cell,
            buckets,
            key_min,
            key_max,
        }
    }

    fn cell_of(&self, p: V3) -> Cell {
        (
            ((p[0] - self.origin[0]) / self.cell).floor() as i64,
            ((p[1] - self.origin[1]) / self.cell).floor() as i64,
            ((p[2] - self.origin[2]) / self.cell).floor() as i64,
        )
    }

    fn bucket_min_distance(&self, key: Cell, p: V3, best: &mut f64) {
        if let Some(list) = self.buckets.get(&key) {
            for &ti in list {
                let [a, b, c] = self.triangles[ti as usize];
                let d = point_to_triangle_distance(p, a, b, c);
                if d < *best {
                    *best = d;
                }
            }
        }
    }

    /// The distance from `p` to the nearest triangle when it is at most `radius` (which must not
    /// exceed the index's cell size), else `None`. Visits only the 27 cells around `p`.
    pub fn distance_within(&self, p: V3, radius: f64) -> Option<f64> {
        debug_assert!(radius <= self.cell * (1.0 + 1e-9));
        let c = self.cell_of(p);
        let mut best = f64::INFINITY;
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    self.bucket_min_distance((c.0 + i, c.1 + j, c.2 + k), p, &mut best);
                }
            }
        }
        (best <= radius).then_some(best)
    }

    /// The exact distance from `p` to the nearest triangle (infinite for an empty mesh), by a
    /// ring search outward from `p`'s cell: after the ring at Chebyshev distance `k`, every
    /// unvisited cell is at least `k` cells away, so the search stops once the best distance
    /// found is within that.
    pub fn distance(&self, p: V3) -> f64 {
        if self.buckets.is_empty() {
            return f64::INFINITY;
        }
        let c = self.cell_of(p);
        let cc = [c.0, c.1, c.2];
        let max_k = (0..3)
            .map(|axis| {
                (cc[axis] - self.key_min[axis])
                    .abs()
                    .max((cc[axis] - self.key_max[axis]).abs())
            })
            .max()
            .unwrap_or(0);
        let mut best = f64::INFINITY;
        for k in 0..=max_k {
            for i in -k..=k {
                for j in -k..=k {
                    let on_shell_ij = i.abs() == k || j.abs() == k;
                    if on_shell_ij {
                        for l in -k..=k {
                            self.bucket_min_distance((c.0 + i, c.1 + j, c.2 + l), p, &mut best);
                        }
                    } else {
                        self.bucket_min_distance((c.0 + i, c.1 + j, c.2 - k), p, &mut best);
                        if k != 0 {
                            self.bucket_min_distance((c.0 + i, c.1 + j, c.2 + k), p, &mut best);
                        }
                    }
                }
            }
            if best <= k as f64 * self.cell {
                break;
            }
        }
        best
    }
}

/// The shortest distance from `p` to any triangle in `mesh`, by brute force over every
/// triangle. For one-off queries; repeated queries should build a `TriangleIndex`.
pub fn point_to_mesh_distance(p: [f32; 3], mesh: &TriangleMesh) -> f64 {
    let p64 = to64(p);
    mesh.triangles
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| to64(mesh.vertices[i as usize]));
            point_to_triangle_distance(p64, a, b, c)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The sample points of one triangle `abc`: a barycentric lattice with `n` subdivisions per edge
/// (`n` chosen so neighbouring samples are at most `spacing` apart), which includes the
/// triangle's vertices and evenly spaced points along its edges. Generated lazily, one point at
/// a time, so sampling a surface never holds more than one point per worker in memory however
/// fine the spacing (a fine wrap of a large part can need hundreds of millions of samples).
#[derive(Clone, Debug)]
pub struct TriangleSamples {
    a: V3,
    ab: V3,
    ac: V3,
    n: usize,
    i: usize,
    j: usize,
}

impl TriangleSamples {
    pub fn new(a: V3, b: V3, c: V3, spacing: f64) -> Self {
        let longest = norm(sub(b, a)).max(norm(sub(c, b))).max(norm(sub(a, c)));
        let n = ((longest / spacing).ceil() as usize).max(1);
        Self {
            a,
            ab: sub(b, a),
            ac: sub(c, a),
            n,
            i: 0,
            j: 0,
        }
    }

    /// How many points this triangle yields in total: `(n + 1)(n + 2) / 2`.
    pub fn total(&self) -> u128 {
        let n = self.n as u128;
        (n + 1) * (n + 2) / 2
    }
}

impl Iterator for TriangleSamples {
    type Item = V3;

    fn next(&mut self) -> Option<V3> {
        if self.i > self.n {
            return None;
        }
        let u = self.i as f64 / self.n as f64;
        let v = self.j as f64 / self.n as f64;
        let p = add(self.a, add(scale(self.ab, u), scale(self.ac, v)));
        self.j += 1;
        if self.j > self.n - self.i {
            self.i += 1;
            self.j = 0;
        }
        Some(p)
    }
}

/// The samples of every triangle of `mesh` (see `TriangleSamples`), streamed — never collected.
pub fn surface_samples(mesh: &TriangleMesh, spacing: f64) -> impl Iterator<Item = V3> + '_ {
    mesh.triangles.iter().flat_map(move |tri| {
        let [a, b, c] = tri.map(|i| to64(mesh.vertices[i as usize]));
        TriangleSamples::new(a, b, c, spacing)
    })
}

fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 16)
}

/// The largest `index.distance` over the samples of `mesh` at `spacing`, with the triangles
/// split across threads and each triangle's samples generated on the fly (memory stays bounded
/// whatever the sample count). `None` when cancelled.
fn max_distance(
    mesh: &TriangleMesh,
    spacing: f64,
    index: &TriangleIndex,
    control: &WrapControl,
    progress: (u32, u32),
) -> Option<f64> {
    if mesh.triangles.is_empty() {
        return Some(0.0);
    }
    let workers = worker_count();
    let chunk = mesh.triangles.len().div_ceil(workers);
    let done = AtomicU32::new(0);
    let total = mesh.triangles.len() as f64;
    let result = std::thread::scope(|scope| {
        let handles: Vec<_> = mesh
            .triangles
            .chunks(chunk)
            .map(|part| {
                let done = &done;
                scope.spawn(move || {
                    let mut best = 0.0_f64;
                    for tri in part {
                        if control.cancelled.load(Ordering::Relaxed) {
                            return None;
                        }
                        let [a, b, c] = tri.map(|i| to64(mesh.vertices[i as usize]));
                        for (n, p) in TriangleSamples::new(a, b, c, spacing).enumerate() {
                            // One triangle can hold millions of samples: stay cancellable.
                            if n % 4096 == 4095 && control.cancelled.load(Ordering::Relaxed) {
                                return None;
                            }
                            best = best.max(index.distance(p));
                        }
                        let finished = done.fetch_add(1, Ordering::Relaxed) as f64 + 1.0;
                        let fraction = (finished / total).min(1.0);
                        let permille =
                            progress.0 + ((progress.1 - progress.0) as f64 * fraction) as u32;
                        control
                            .progress_permille
                            .fetch_max(permille, Ordering::Relaxed);
                    }
                    Some(best)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(None))
            .collect::<Option<Vec<f64>>>()
    })?;
    Some(result.into_iter().fold(0.0, f64::max))
}

/// Measures the deviation between `wrapped` and `original` (see the module doc), both in the
/// mesh's own unit, sampling both surfaces every `resolution / SAMPLES_PER_RESOLUTION`.
pub fn measure_deviation(
    original: &TriangleMesh,
    wrapped: &TriangleMesh,
    resolution: f64,
    control: &WrapControl,
) -> Result<(f64, f64), WrapError> {
    let spacing = resolution / SAMPLES_PER_RESOLUTION;
    let origin_of = |mesh: &TriangleMesh| {
        let bbox = mesh.bounding_box();
        [bbox.min[0] as f64, bbox.min[1] as f64, bbox.min[2] as f64]
    };
    let original_index = TriangleIndex::new(original, origin_of(original), resolution);
    let wrapped_index = TriangleIndex::new(wrapped, origin_of(wrapped), resolution);
    let wrapped_to_original = max_distance(wrapped, spacing, &original_index, control, (700, 850))
        .ok_or(WrapError::Cancelled)?;
    let original_to_wrapped = max_distance(original, spacing, &wrapped_index, control, (850, 990))
        .ok_or(WrapError::Cancelled)?;
    Ok((wrapped_to_original, original_to_wrapped))
}

/// Issue #44: the empty voxels the occupied band encloses, found without visiting the band's
/// whole bounding volume (the cost scales with the band, like the rest of the wrap).
///
/// Each voxel column `(i, j)` holding band voxels is split along `k` into occupied runs and the
/// empty *gaps* between them. The gap below a column's first run and the one above its last
/// run reach infinity, so they are outside. Each finite gap joins (union-find) every gap of a
/// face-adjacent column `(i±1, j)` / `(i, j±1)` whose `k` range overlaps it, since those
/// voxels are face neighbours. A neighbour column with no band voxels at all is empty from top
/// to bottom, so it is outside too. Within a column two gaps are always separated by occupied
/// voxels, so every face-connected path of empty voxels is followed. A finite gap that never
/// joins the outside is enclosed by the band: its voxels are interior.
/// A finite empty run in one voxel column: its first and last `k` (inclusive) and a union-find
/// id.
type Gap = (i64, i64, usize);

struct InteriorGaps {
    /// Per column, its finite interior gaps as inclusive `k` ranges, sorted.
    interior: HashMap<(i64, i64), Vec<(i64, i64)>>,
}

impl InteriorGaps {
    fn new(occupied: &[Cell]) -> Self {
        // Occupied k values per column, sorted (`occupied` is sorted by (i, j, k)).
        let mut columns: HashMap<(i64, i64), Vec<i64>> = HashMap::new();
        for &(i, j, k) in occupied {
            columns.entry((i, j)).or_default().push(k);
        }
        // Each column's finite gaps, with a union-find id; id 0 is "outside".
        let mut gaps: HashMap<(i64, i64), Vec<Gap>> = HashMap::new();
        let mut parent: Vec<usize> = vec![0];
        for (&column, ks) in &columns {
            let mut list = Vec::new();
            for pair in ks.windows(2) {
                if pair[1] > pair[0] + 1 {
                    list.push((pair[0] + 1, pair[1] - 1, parent.len()));
                    parent.push(parent.len());
                }
            }
            gaps.insert(column, list);
        }
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        fn union(parent: &mut [usize], a: usize, b: usize) {
            let (ra, rb) = (find(parent, a), find(parent, b));
            // Keep "outside" (0) as the root so it is easy to test.
            if ra < rb {
                parent[rb] = ra;
            } else {
                parent[ra] = rb;
            }
        }
        for (&(i, j), list) in &gaps {
            for &(lo, hi, id) in list {
                for neighbour in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
                    let Some(ks) = columns.get(&neighbour) else {
                        union(&mut parent, id, 0);
                        continue;
                    };
                    // The neighbour's infinite gaps are outside.
                    if lo < ks[0] || hi > ks[ks.len() - 1] {
                        union(&mut parent, id, 0);
                    }
                    for &(nlo, nhi, nid) in &gaps[&neighbour] {
                        if nlo <= hi && lo <= nhi {
                            union(&mut parent, id, nid);
                        }
                    }
                }
            }
        }
        let mut interior: HashMap<(i64, i64), Vec<(i64, i64)>> = HashMap::new();
        for (&column, list) in &gaps {
            let inside: Vec<(i64, i64)> = list
                .iter()
                .filter(|&&(_, _, id)| find(&mut parent, id) != 0)
                .map(|&(lo, hi, _)| (lo, hi))
                .collect();
            if !inside.is_empty() {
                interior.insert(column, inside);
            }
        }
        Self { interior }
    }

    /// Whether the empty voxel `cell` is enclosed by the band.
    fn contains(&self, (i, j, k): Cell) -> bool {
        self.interior
            .get(&(i, j))
            .is_some_and(|ranges| ranges.iter().any(|&(lo, hi)| lo <= k && k <= hi))
    }
}

/// Floor division for possibly-negative grid indices.
fn div_floor(a: i64, b: i64) -> i64 {
    let q = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

/// Wraps `mesh` with a watertight surface at `resolution` (in the mesh's own length unit) and
/// reports the deviation between the two. `mesh` itself is never mutated — on any error the
/// caller's geometry is simply never replaced.
pub fn wrap_surface(
    mesh: &TriangleMesh,
    resolution: f64,
) -> Result<(TriangleMesh, WrapReport), WrapError> {
    wrap_surface_with_control(mesh, resolution, &WrapControl::default())
}

/// `wrap_surface`, reporting progress through and honouring cancellation from `control`.
pub fn wrap_surface_with_control(
    mesh: &TriangleMesh,
    resolution: f64,
    control: &WrapControl,
) -> Result<(TriangleMesh, WrapReport), WrapError> {
    if resolution.is_nan() || resolution <= 0.0 || !resolution.is_finite() {
        return Err(WrapError::NonPositiveResolution);
    }
    if mesh.triangles.is_empty() {
        return Err(WrapError::EmptyMesh);
    }
    let h = resolution;
    let s = h / VOXELS_PER_RESOLUTION;
    let t = h - s / std::f64::consts::SQRT_2;
    let voxels_per_cell = VOXELS_PER_RESOLUTION.powi(3).ceil() as u64 + 1;
    // Cheap up-front bound from the surface area (a cell of side h holds at most ~√3 h² of a
    // plane), so a hopelessly fine resolution is refused before any index is built.
    let area: f64 = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| to64(mesh.vertices[i as usize]));
            let (u, v) = (sub(b, a), sub(c, a));
            0.5 * norm([
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ])
        })
        .sum();
    // Saturating: a large part at a tiny typed resolution must be refused as too fine, not
    // overflow (a panic in debug builds, a wrapped small count that passes in release).
    let estimated_voxels = ((area / (h * h)).ceil() as u64).saturating_mul(voxels_per_cell);
    if estimated_voxels > MAX_CANDIDATE_VOXELS {
        return Err(WrapError::TooFine {
            candidate_voxels: estimated_voxels,
        });
    }
    let bbox = mesh.bounding_box();
    let origin = [
        bbox.min[0] as f64 - h,
        bbox.min[1] as f64 - h,
        bbox.min[2] as f64 - h,
    ];
    let index = TriangleIndex::new(mesh, origin, h);

    // Index cells next to the surface: only voxels whose lower corner lies in one of these can
    // be occupied (that corner is within t <= h of some triangle point, which lies in a listed
    // cell at most one cell away).
    let mut candidates: HashSet<Cell> = HashSet::new();
    for key in index.buckets.keys() {
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    candidates.insert((key.0 + i, key.1 + j, key.2 + k));
                }
            }
        }
    }
    let mut candidates: Vec<Cell> = candidates.into_iter().collect();
    candidates.sort_unstable();
    let candidate_voxels = candidates.len() as u64 * voxels_per_cell;
    if candidate_voxels > MAX_CANDIDATE_VOXELS {
        return Err(WrapError::TooFine { candidate_voxels });
    }

    // The voxel range whose lower corner falls inside index cell `c` along one axis: voxel `i`
    // has its lower corner at i*s = i*2h/5, inside [c*h, (c+1)*h) iff 5c <= 2i < 5c + 5.
    let voxel_range = |c: i64| -> std::ops::RangeInclusive<i64> {
        let lo = -div_floor(-(5 * c), 2); // ceil(5c/2)
        let hi = -div_floor(-(5 * c + 5), 2) - 1; // ceil((5c+5)/2) - 1
        lo..=hi
    };

    let workers = worker_count();
    let chunk = candidates.len().div_ceil(workers).max(1);
    let done = AtomicU32::new(0);
    let total = candidates.len().max(1) as f64;
    let parts: Option<Vec<Vec<Cell>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = candidates
            .chunks(chunk)
            .map(|part| {
                let index = &index;
                let done = &done;
                scope.spawn(move || {
                    let mut corner_cache: HashMap<Cell, bool> = HashMap::new();
                    let mut occupied = Vec::new();
                    for cell in part {
                        if control.cancelled.load(Ordering::Relaxed) {
                            return None;
                        }
                        for i in voxel_range(cell.0) {
                            for j in voxel_range(cell.1) {
                                for k in voxel_range(cell.2) {
                                    let all_within = (0..2).all(|di| {
                                        (0..2).all(|dj| {
                                            (0..2).all(|dk| {
                                                let corner = (i + di, j + dj, k + dk);
                                                *corner_cache.entry(corner).or_insert_with(|| {
                                                    let p = [
                                                        origin[0] + corner.0 as f64 * s,
                                                        origin[1] + corner.1 as f64 * s,
                                                        origin[2] + corner.2 as f64 * s,
                                                    ];
                                                    index.distance_within(p, t).is_some()
                                                })
                                            })
                                        })
                                    });
                                    if all_within {
                                        occupied.push((i, j, k));
                                    }
                                }
                            }
                        }
                        let finished = done.fetch_add(1, Ordering::Relaxed) as f64 + 1.0;
                        control
                            .progress_permille
                            .fetch_max((600.0 * finished / total) as u32, Ordering::Relaxed);
                    }
                    Some(occupied)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(None))
            .collect()
    });
    let mut occupied: Vec<Cell> = parts.ok_or(WrapError::Cancelled)?.concat();
    occupied.sort_unstable();
    let occupied_set: HashSet<Cell> = occupied.iter().copied().collect();
    if control.cancelled.load(Ordering::Relaxed) {
        return Err(WrapError::Cancelled);
    }
    // Issue #44: the band encloses the body's core but does not fill it, so its boundary was a
    // double shell: the outer surface plus an inner one around a cavity. Fill every empty
    // region the band encloses before extracting the surface, so only the outer surface is
    // emitted.
    let interior = InteriorGaps::new(&occupied);
    let solid = |c: Cell| occupied_set.contains(&c) || interior.contains(c);

    let mut vertex_of: HashMap<Cell, u32> = HashMap::new();
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut vertex_index = |idx: Cell| -> u32 {
        *vertex_of.entry(idx).or_insert_with(|| {
            let i = vertices.len() as u32;
            vertices.push([
                (origin[0] + idx.0 as f64 * s) as f32,
                (origin[1] + idx.1 as f64 * s) as f32,
                (origin[2] + idx.2 as f64 * s) as f32,
            ]);
            i
        })
    };
    // The 6 face directions, each naming the 4 corner offsets (in a consistent outward winding)
    // of the face shared between a voxel and its neighbour one step in that direction.
    const FACES: [([i64; 3], [[i64; 3]; 4]); 6] = [
        ([1, 0, 0], [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]]),
        ([-1, 0, 0], [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]]),
        ([0, 1, 0], [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]]),
        ([0, -1, 0], [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]]),
        ([0, 0, 1], [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]),
        ([0, 0, -1], [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]]),
    ];
    for cell in &occupied {
        for (dir, corners) in &FACES {
            let neighbour = (cell.0 + dir[0], cell.1 + dir[1], cell.2 + dir[2]);
            if solid(neighbour) {
                continue;
            }
            let idx = corners.map(|c| vertex_index((cell.0 + c[0], cell.1 + c[1], cell.2 + c[2])));
            triangles.push([idx[0], idx[1], idx[2]]);
            triangles.push([idx[0], idx[2], idx[3]]);
        }
    }
    control.progress_permille.fetch_max(700, Ordering::Relaxed);
    if control.cancelled.load(Ordering::Relaxed) {
        return Err(WrapError::Cancelled);
    }

    let wrapped = TriangleMesh {
        vertices,
        triangles,
    };
    let (wrapped_to_original, original_to_wrapped) = measure_deviation(mesh, &wrapped, h, control)?;
    let remaining_open_loops = crate::watertight::open_edge_loops(&wrapped).len();
    control.progress_permille.store(1000, Ordering::Relaxed);

    Ok((
        wrapped,
        WrapReport {
            largest_deviation: wrapped_to_original,
            wrapped_to_original,
            original_to_wrapped,
            remaining_open_loops,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::two_overlapping_parts_with_gaps;

    /// Independent point-to-triangle distance for the test's own check — a different
    /// construction from `point_to_triangle_distance` (Voronoi regions): project onto the
    /// triangle's plane; if the projection's barycentric coordinates are all non-negative the
    /// distance is the plane distance, otherwise it is the nearest of the three edge segments.
    fn independent_point_triangle(p: V3, a: V3, b: V3, c: V3) -> f64 {
        fn cross(u: V3, v: V3) -> V3 {
            [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ]
        }
        fn segment(p: V3, a: V3, b: V3) -> f64 {
            let ab = sub(b, a);
            let len2 = dot(ab, ab);
            let t = if len2 == 0.0 {
                0.0
            } else {
                (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0)
            };
            norm(sub(p, add(a, scale(ab, t))))
        }
        let n = cross(sub(b, a), sub(c, a));
        let n2 = dot(n, n);
        if n2 > 0.0 {
            let dist_plane = dot(sub(p, a), n) / n2.sqrt();
            let q = sub(p, scale(n, dot(sub(p, a), n) / n2));
            let w_a = dot(cross(sub(b, q), sub(c, q)), n);
            let w_b = dot(cross(sub(c, q), sub(a, q)), n);
            let w_c = dot(cross(sub(a, q), sub(b, q)), n);
            if w_a >= 0.0 && w_b >= 0.0 && w_c >= 0.0 {
                return dist_plane.abs();
            }
        }
        segment(p, a, b).min(segment(p, b, c)).min(segment(p, c, a))
    }

    fn brute_force_distance(p: V3, mesh: &TriangleMesh) -> f64 {
        mesh.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| {
                    let v = mesh.vertices[i as usize];
                    [v[0] as f64, v[1] as f64, v[2] as f64]
                });
                independent_point_triangle(p, a, b, c)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// The test's own sampler: on every triangle, its vertices, its edge midpoints and
    /// quarter-points, and a grid of interior points at `per_edge` subdivisions — not
    /// `surface_samples`.
    fn independent_samples(mesh: &TriangleMesh, per_edge: usize) -> Vec<V3> {
        let mut out = Vec::new();
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| {
                let v = mesh.vertices[i as usize];
                [v[0] as f64, v[1] as f64, v[2] as f64]
            });
            for i in 0..=per_edge {
                for j in 0..=(per_edge - i) {
                    let k = per_edge - i - j;
                    let (wa, wb, wc) = (
                        i as f64 / per_edge as f64,
                        j as f64 / per_edge as f64,
                        k as f64 / per_edge as f64,
                    );
                    out.push([
                        wa * a[0] + wb * b[0] + wc * c[0],
                        wa * a[1] + wb * b[1] + wc * c[1],
                        wa * a[2] + wb * b[2] + wc * c[2],
                    ]);
                }
            }
        }
        out
    }

    /// TOR-01-puC1MPt: an STL of two overlapping parts with gaps that still has 3 open-edge
    /// loops after Repair, wrapped at 2 mm, is watertight (0 loops). The reported deviation of
    /// the wrapped surface from the original is no greater than 2 mm, and each reported
    /// deviation (wrapped→original, and original→wrapped) equals an independent brute-force
    /// point-to-surface measurement (a different sampler and distance construction) within 1%.
    /// The original→wrapped value is not bounded: the overlapping parts' buried walls make it
    /// larger than the wrap resolution.
    #[test]
    fn test_tor_01_puc1mpt_wrap_closes_repaired_surface_within_bound_and_independent_check() {
        let mut original = two_overlapping_parts_with_gaps();
        let repair = crate::repair::repair(&mut original);
        assert_eq!(
            repair.remaining_open_loops, 3,
            "Given: still 3 open-edge loops after Repair"
        );
        assert_eq!(crate::watertight::open_edge_loops(&original).len(), 3);

        let (wrapped, report) =
            wrap_surface(&original, 2.0).expect("a positive resolution should wrap");

        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(crate::watertight::open_edge_loops(&wrapped).len(), 0);
        assert!(
            report.largest_deviation <= 2.0,
            "largest deviation {} must not exceed 2 mm",
            report.largest_deviation
        );
        assert_eq!(report.largest_deviation, report.wrapped_to_original);

        // Independent measurement: densely sampled both ways, brute force over every triangle.
        let wrapped_to_original = independent_samples(&wrapped, 12)
            .into_iter()
            .map(|p| brute_force_distance(p, &original))
            .fold(0.0, f64::max);
        let original_to_wrapped = independent_samples(&original, 40)
            .into_iter()
            .map(|p| brute_force_distance(p, &wrapped))
            .fold(0.0, f64::max);
        for (name, reported, independent) in [
            (
                "wrapped to original",
                report.wrapped_to_original,
                wrapped_to_original,
            ),
            (
                "original to wrapped",
                report.original_to_wrapped,
                original_to_wrapped,
            ),
        ] {
            let relative = (independent - reported).abs() / independent;
            assert!(
                relative <= 0.01,
                "{name}: reported {reported} vs independent {independent}: {:.3}% apart",
                relative * 100.0
            );
        }
        // The overlapping parts' buried walls are why the reverse value is reported, not
        // bounded.
        assert!(
            report.original_to_wrapped > 2.0,
            "expected buried walls beyond 2 mm: {}",
            report.original_to_wrapped
        );
    }

    /// TOR-01-15Ha9W0: a zero or negative wrap resolution is rejected and nothing is produced.
    #[test]
    fn test_wrap_rejects_non_positive_resolution() {
        let original = two_overlapping_parts_with_gaps();
        for bad in [0.0, -1.0, f64::NAN] {
            assert_eq!(
                wrap_surface(&original, bad),
                Err(WrapError::NonPositiveResolution)
            );
        }
    }

    /// A resolution far too fine for the part is refused as too fine — the voxel estimate
    /// saturates instead of overflowing.
    #[test]
    fn test_wrap_refuses_an_absurdly_fine_resolution_without_overflow() {
        let original = two_overlapping_parts_with_gaps();
        assert!(matches!(
            wrap_surface(&original, 1e-12),
            Err(WrapError::TooFine { .. })
        ));
    }

    /// Cancelling stops the wrap with `Cancelled` instead of a result.
    #[test]
    fn test_cancelled_wrap_returns_cancelled() {
        let original = two_overlapping_parts_with_gaps();
        let control = WrapControl::default();
        control.cancelled.store(true, Ordering::Relaxed);
        assert_eq!(
            wrap_surface_with_control(&original, 2.0, &control),
            Err(WrapError::Cancelled)
        );
    }

    /// The indexed distance query matches brute force (same primitive, different search).
    #[test]
    fn test_indexed_distance_matches_brute_force() {
        let mesh = two_overlapping_parts_with_gaps();
        let index = TriangleIndex::new(&mesh, [-3.0, -3.0, -3.0], 1.3);
        for p in [
            [0.1, 0.2, 0.3],
            [10.0, -4.0, 2.0],
            [3.7, 2.0, 2.0],
            [-20.0, 30.0, 5.0],
        ] {
            let indexed = index.distance(p);
            let brute = point_to_mesh_distance([p[0] as f32, p[1] as f32, p[2] as f32], &mesh);
            assert!(
                (indexed - brute).abs() < 1e-5,
                "{p:?}: {indexed} vs {brute}"
            );
        }
    }

    /// The index lists exactly the cells within half a cell diagonal of each triangle (the
    /// brute-force walk over the triangle's whole box), and a long sliver along a diagonal at
    /// a fine cell size is indexed quickly instead of testing every cell of its box (~1e9).
    #[test]
    fn test_index_lists_the_same_cells_as_a_full_box_walk_and_slivers_stay_cheap() {
        let mesh = two_overlapping_parts_with_gaps();
        let (origin, cell) = ([-3.0, -3.0, -3.0], 0.37);
        let index = TriangleIndex::new(&mesh, origin, cell);
        let half_diagonal = 0.5 * 3f64.sqrt() * cell * (1.0 + 1e-9);
        let mut expected: HashMap<Cell, Vec<u32>> = HashMap::new();
        for (ti, tri) in index.triangles.iter().enumerate() {
            let cell_of = |v: V3, a: usize| ((v[a] - origin[a]) / cell).floor() as i64;
            let lo = |a: usize| tri.iter().map(|v| cell_of(*v, a)).min().unwrap();
            let hi = |a: usize| tri.iter().map(|v| cell_of(*v, a)).max().unwrap();
            for i in lo(0)..=hi(0) {
                for j in lo(1)..=hi(1) {
                    for k in lo(2)..=hi(2) {
                        let c = [
                            origin[0] + (i as f64 + 0.5) * cell,
                            origin[1] + (j as f64 + 0.5) * cell,
                            origin[2] + (k as f64 + 0.5) * cell,
                        ];
                        let d = point_to_triangle_distance(c, tri[0], tri[1], tri[2]);
                        // Cells right at the boundary may round either way.
                        if d <= half_diagonal * (1.0 - 1e-9) {
                            expected.entry((i, j, k)).or_default().push(ti as u32);
                        } else if d > half_diagonal * (1.0 + 1e-9) {
                            assert!(
                                !index
                                    .buckets
                                    .get(&(i, j, k))
                                    .is_some_and(|b| b.contains(&(ti as u32))),
                                "triangle {ti} listed in far cell {:?}",
                                (i, j, k)
                            );
                        }
                    }
                }
            }
        }
        for (key, tris) in &expected {
            let got = index.buckets.get(key).cloned().unwrap_or_default();
            for t in tris {
                assert!(got.contains(t), "cell {key:?} is missing triangle {t}");
            }
            let mut dedup = got.clone();
            dedup.dedup();
            assert_eq!(dedup, got, "cell {key:?} lists a triangle twice");
        }

        // A 100-unit sliver along the body diagonal at h = 0.01: its box is 1e12 cells.
        let sliver = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [100.0, 100.0, 100.0],
                [100.0, 100.0, 100.01],
            ],
            triangles: vec![[0, 1, 2]],
        };
        let started = std::time::Instant::now();
        let index = TriangleIndex::new(&sliver, [-0.01; 3], 0.01);
        assert!(!index.buckets.is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn test_point_to_triangle_distance_of_point_above_centroid() {
        let d = point_to_triangle_distance(
            [0.25, 0.25, 1.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        assert!((d - 1.0).abs() < 1e-9, "expected distance ~1.0, got {d}");
    }

    /// Deviation sampling is streamed, never collected: a triangle needing ~5e11 samples (a
    /// 1 m face sampled every 1 µm — terabytes if materialised) yields its first points at once,
    /// and the lattice is the documented one (vertices included, exact count).
    #[test]
    fn test_deviation_samples_are_streamed_with_bounded_memory() {
        let huge = TriangleSamples::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1e-6);
        assert!(huge.total() > 400_000_000_000, "{}", huge.total());
        let first: Vec<V3> = huge.take(3).collect();
        assert_eq!(first[0], [0.0, 0.0, 0.0]);
        assert_eq!(first.len(), 3);

        let small = TriangleSamples::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.25);
        let total = small.total();
        let points: Vec<V3> = small.collect();
        assert_eq!(points.len() as u128, total);
        // Longest edge √2, spacing 0.25: n = ceil(5.66) = 6, so (6 + 1)(6 + 2) / 2 points.
        assert_eq!(points.len(), 28);
        for corner in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            assert!(points.contains(&corner), "{corner:?}");
        }
    }

    /// A closed axis-aligned box from `min` to `max`, outward-wound.
    fn closed_box(min: [f32; 3], max: [f32; 3]) -> TriangleMesh {
        let v = |x: usize, y: usize, z: usize| {
            [
                if x == 0 { min[0] } else { max[0] },
                if y == 0 { min[1] } else { max[1] },
                if z == 0 { min[2] } else { max[2] },
            ]
        };
        TriangleMesh {
            vertices: vec![
                v(0, 0, 0),
                v(1, 0, 0),
                v(1, 1, 0),
                v(0, 1, 0),
                v(0, 0, 1),
                v(1, 0, 1),
                v(1, 1, 1),
                v(0, 1, 1),
            ],
            triangles: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [1, 2, 6],
                [1, 6, 5],
                [2, 3, 7],
                [2, 7, 6],
                [3, 0, 4],
                [3, 4, 7],
            ],
        }
    }

    /// Several closed boxes in one (overlapping) mesh.
    fn union_of(boxes: &[([f32; 3], [f32; 3])]) -> TriangleMesh {
        let mut out = TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        };
        for (min, max) in boxes {
            let b = closed_box(*min, *max);
            let base = out.vertices.len() as u32;
            out.vertices.extend(b.vertices);
            out.triangles
                .extend(b.triangles.iter().map(|t| t.map(|i| i + base)));
        }
        out
    }

    /// The volume a closed, consistently outward-wound surface encloses (divergence theorem).
    fn enclosed_volume(mesh: &TriangleMesh) -> f64 {
        mesh.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| to64(mesh.vertices[i as usize]));
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }

    /// How many vertex-connected pieces the surface is made of.
    fn connected_pieces(mesh: &TriangleMesh) -> usize {
        let mut parent: Vec<usize> = (0..mesh.vertices.len()).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| i as usize);
            for (u, v) in [(a, b), (b, c)] {
                let (ru, rv) = (find(&mut parent, u), find(&mut parent, v));
                parent[ru] = rv;
            }
        }
        let used: HashSet<usize> = mesh
            .triangles
            .iter()
            .flatten()
            .map(|&i| i as usize)
            .collect();
        used.into_iter()
            .map(|v| find(&mut parent, v))
            .collect::<HashSet<_>>()
            .len()
    }

    /// Issue #44 on TOR-01-puC1MPt's own fixture (two overlapping parts with gaps, still 3
    /// open-edge loops after Repair, wrapped at 2 mm): the wrap is one connected outer shell,
    /// and a material point in the core of either part, or in their overlap, is rejected by
    /// TOR-02-LHT4CV6's inside-geometry check. Before, that core was an empty cavity inside a
    /// second shell, so the point read as outside.
    #[test]
    fn test_issue_44_fixture_wrap_is_one_shell_and_core_material_points_are_rejected() {
        let mut original = two_overlapping_parts_with_gaps();
        crate::repair::repair(&mut original);
        assert_eq!(crate::watertight::open_edge_loops(&original).len(), 3);
        let (wrapped, report) = wrap_surface(&original, 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(connected_pieces(&wrapped), 1, "one outer shell, no cavity");
        let (domain_min, domain_max) = ([-50.0; 3], [50.0; 3]);
        for (what, point) in [
            ("core of part A", [2.0, 2.0, 2.0]),
            ("core of part B", [5.5, 2.25, 2.25]),
            ("overlap of A and B", [3.75, 2.0, 2.0]),
        ] {
            assert_eq!(
                crate::domain::check_material_point(point, &wrapped, domain_min, domain_max),
                Some(crate::domain::MaterialPointProblem::InsideGeometry),
                "{what}"
            );
        }
        // A point well outside the parts, inside the domain, is accepted.
        assert_eq!(
            crate::domain::check_material_point(
                [-20.0, 2.0, 2.0],
                &wrapped,
                domain_min,
                domain_max
            ),
            None
        );
    }

    /// Issue #44: a closed 20 mm cube wrapped at 2 mm is one outer surface. Before, the voxel
    /// band (about 2.9 mm thick) left the cube's core empty, so the wrap had a second, inner
    /// shell around a cavity, about twice the triangles, and a point at the cube's centre
    /// tested as outside the wrapped surface (TOR-02-LHT4CV6's inside check passed it). Now the
    /// wrap is one connected piece enclosing at least the cube's volume, and the centre is
    /// inside it.
    #[test]
    fn test_issue_44_wrap_is_one_outer_shell_and_its_core_is_inside() {
        let cube = closed_box([0.0; 3], [20.0; 3]);
        let (wrapped, report) = wrap_surface(&cube, 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(connected_pieces(&wrapped), 1, "one shell, no cavity");
        let volume = enclosed_volume(&wrapped);
        assert!(volume > 8000.0, "encloses the cube: {volume}");
        assert!(volume < 24.0f64.powi(3), "within the 2 mm band: {volume}");
        assert!(crate::domain::point_in_mesh([10.0, 10.0, 10.0], &wrapped));
        assert!(crate::domain::point_in_mesh([3.0, 3.0, 3.0], &wrapped));
        assert!(!crate::domain::point_in_mesh([-5.0, 10.0, 10.0], &wrapped));
        assert!(report.largest_deviation <= 2.0, "{report:?}");
    }

    /// Issue #44: filling the interior never fills a through-hole. A square ring (30 mm outer,
    /// 10 mm hole, 6 mm thick) is wrapped at 2 mm with its hole along Z, and again rotated so
    /// the hole runs along X (the fill's column scans are along Z, so that hole is only reached
    /// across columns). In both, the hole's centre stays outside the wrap and the ring's
    /// material inside it, and the ring's own core is filled.
    #[test]
    fn test_issue_44_wrap_keeps_through_holes_open() {
        // Four bars around a 10 x 10 hole centred at (15, 15), in the XY plane, 6 mm thick.
        let ring_z = union_of(&[
            ([0.0, 0.0, 0.0], [30.0, 10.0, 6.0]),
            ([0.0, 20.0, 0.0], [30.0, 30.0, 6.0]),
            ([0.0, 0.0, 0.0], [10.0, 30.0, 6.0]),
            ([20.0, 0.0, 0.0], [30.0, 30.0, 6.0]),
        ]);
        // The same ring standing in the YZ plane: (x, y, z) -> (z, y, x).
        let mut ring_x = ring_z.clone();
        for v in &mut ring_x.vertices {
            *v = [v[2], v[1], v[0]];
        }
        for t in &mut ring_x.triangles {
            t.swap(1, 2);
        }
        // And with the hole along Y: (x, y, z) -> (x, z, y).
        let mut ring_y = ring_z.clone();
        for v in &mut ring_y.vertices {
            *v = [v[0], v[2], v[1]];
        }
        for t in &mut ring_y.triangles {
            t.swap(1, 2);
        }
        for (label, ring, hole, material) in [
            ("hole along Z", &ring_z, [15.0, 15.0, 3.0], [5.0, 15.0, 3.0]),
            ("hole along X", &ring_x, [3.0, 15.0, 15.0], [3.0, 15.0, 5.0]),
            ("hole along Y", &ring_y, [15.0, 3.0, 15.0], [5.0, 3.0, 15.0]),
        ] {
            let (wrapped, report) = wrap_surface(ring, 2.0).unwrap();
            assert_eq!(report.remaining_open_loops, 0, "{label}");
            assert!(
                !crate::domain::point_in_mesh(hole, &wrapped),
                "{label}: the hole stays open"
            );
            assert!(
                crate::domain::point_in_mesh(material, &wrapped),
                "{label}: the ring's material is inside"
            );
            assert!(enclosed_volume(&wrapped) > 0.0, "{label}");
        }
    }

    /// A square plate (30 x 30 mm, 6 mm thick) with a centred through-hole `width` wide along Z.
    fn plate_with_hole(width: f32) -> TriangleMesh {
        let (lo, hi) = (15.0 - width / 2.0, 15.0 + width / 2.0);
        union_of(&[
            ([0.0, 0.0, 0.0], [30.0, lo, 6.0]),
            ([0.0, hi, 0.0], [30.0, 30.0, 6.0]),
            ([0.0, 0.0, 0.0], [lo, 30.0, 6.0]),
            ([hi, 0.0, 0.0], [30.0, 30.0, 6.0]),
        ])
    }

    /// Issue #44: a bent channel stays open. A 30 x 30 x 10 mm block holds an L-shaped tunnel,
    /// 10 mm wide and 6 mm high, entering from the -X face and leaving by the +Y face; it has
    /// lids above and below, so the tunnel is reached only from those two faces. The wrap fills
    /// the block's core but not the tunnel: points in both arms and the bend stay outside, the
    /// block's walls and lids are inside.
    #[test]
    fn test_issue_44_wrap_keeps_a_bent_channel_open() {
        let block = union_of(&[
            // Lids.
            ([0.0, 0.0, 0.0], [30.0, 30.0, 2.0]),
            ([0.0, 0.0, 8.0], [30.0, 30.0, 10.0]),
            // Walls around the tunnel (x 0..20 along y 10..20, then y 10..30 along x 10..20).
            ([0.0, 0.0, 2.0], [30.0, 10.0, 8.0]),
            ([20.0, 10.0, 2.0], [30.0, 30.0, 8.0]),
            ([0.0, 20.0, 2.0], [10.0, 30.0, 8.0]),
        ]);
        let (wrapped, report) = wrap_surface(&block, 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(connected_pieces(&wrapped), 1);
        for (what, point) in [
            ("the entry arm", [4.3, 15.1, 5.2]),
            ("the bend", [15.1, 15.2, 5.1]),
            ("the exit arm", [15.2, 26.3, 4.9]),
        ] {
            assert!(
                !crate::domain::point_in_mesh(point, &wrapped),
                "{what}: the tunnel stays open"
            );
        }
        for (what, point) in [
            ("the wall beside the exit arm", [25.1, 25.2, 5.1]),
            ("the wall between the arms", [4.2, 25.3, 5.2]),
            ("the bottom wall", [15.1, 4.3, 5.2]),
            ("the lid", [15.1, 15.2, 9.0]),
        ] {
            assert!(
                crate::domain::point_in_mesh(point, &wrapped),
                "{what}: solid is inside"
            );
        }
    }

    /// Issue #44: a diagonal through-hole stays open. A 30 x 30 x 6 mm plate is built from four
    /// stacked 1.5 mm layers, each with an 8 x 8 mm hole whose centre moves 2 mm in X per layer,
    /// so the hole runs diagonally through the plate (each layer's hole overlaps the next).
    /// The hole's centre line stays outside the wrap in every layer; the plate stays inside.
    #[test]
    fn test_issue_44_wrap_keeps_a_diagonal_hole_open() {
        // Each layer is the 30 x 30 plate minus its hole, as four bars.
        let mut parts: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for layer in 0..4 {
            let (z0, z1) = (layer as f32 * 1.5, (layer + 1) as f32 * 1.5);
            let cx = 11.0 + layer as f32 * 2.0;
            let (lo, hi) = (cx - 4.0, cx + 4.0);
            parts.push(([0.0, 0.0, z0], [30.0, 11.0, z1]));
            parts.push(([0.0, 19.0, z0], [30.0, 30.0, z1]));
            parts.push(([0.0, 11.0, z0], [lo, 19.0, z1]));
            parts.push(([hi, 11.0, z0], [30.0, 19.0, z1]));
        }
        let plate = union_of(&parts);
        let (wrapped, report) = wrap_surface(&plate, 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        // The hole's centre line (15, 15) at each layer's mid height, x = 11 + 2 * layer + 0.1.
        for layer in 0..4 {
            let point = [11.1 + layer as f32 * 2.0, 15.1, (layer as f32 + 0.5) * 1.5];
            assert!(
                !crate::domain::point_in_mesh(point, &wrapped),
                "layer {layer}: the diagonal hole stays open at {point:?}"
            );
        }
        for (what, point) in [
            ("the plate's corner", [3.1, 3.2, 3.0]),
            ("beside the hole", [26.1, 15.2, 3.1]),
        ] {
            assert!(crate::domain::point_in_mesh(point, &wrapped), "{what}");
        }
    }

    /// Issue #44: a hole about one band width wide is bridged by design. The band reaches
    /// `t = h - s/sqrt(2)` (1.43 mm at 2 mm) from the surface, so a gap narrower than `2t`
    /// (2.86 mm) is closed: a 1.5 mm hole fills in (its centre reads inside the wrap), and a
    /// 4 mm hole, wider than `2t`, stays open. Neither leaves a cavity or a second shell.
    #[test]
    fn test_issue_44_hole_of_one_band_width_is_bridged_and_a_wider_one_stays_open() {
        let centre = [15.1, 15.2, 3.1];
        let (bridged, report) = wrap_surface(&plate_with_hole(1.5), 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(connected_pieces(&bridged), 1);
        assert!(
            crate::domain::point_in_mesh(centre, &bridged),
            "a 1.5 mm hole is bridged (documented: gaps under 2t close)"
        );
        let (open, report) = wrap_surface(&plate_with_hole(4.0), 2.0).unwrap();
        assert_eq!(report.remaining_open_loops, 0);
        assert_eq!(connected_pieces(&open), 1);
        assert!(
            !crate::domain::point_in_mesh(centre, &open),
            "a 4 mm hole stays open"
        );
    }
}
