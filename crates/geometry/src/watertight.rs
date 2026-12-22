//! Watertight check: finds open-edge loops (boundary edges — ones belonging to only one
//! triangle) and groups them into loops. TOR-01-aTvQGp0.

use crate::mesh::TriangleMesh;
use std::collections::HashMap;

/// One open-edge loop: the ordered vertex indices walking its boundary.
///
/// `closed` is `false` when the walk had to stop at a non-manifold junction vertex (shared by
/// more than two boundary edges) before it could trace a full ring back to its start — the
/// vertex list is then a partial chain, not a hole repair can safely fan-triangulate.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenEdgeLoop {
    pub vertices: Vec<u32>,
    pub closed: bool,
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Every edge of every triangle as `min << 32 | max`, sorted: equal keys are one edge, and the
/// length of a run of equal keys is the number of triangles sharing it. A sort of plain integers
/// is several times faster than counting in a `HashMap`, which matters at 10 million triangles
/// (GEO-16).
fn sorted_edge_keys(mesh: &TriangleMesh) -> Vec<u64> {
    let mut keys = Vec::with_capacity(mesh.triangles.len() * 3);
    for tri in &mesh.triangles {
        for i in 0..3 {
            let (a, b) = edge_key(tri[i], tri[(i + 1) % 3]);
            keys.push(u64::from(a) << 32 | u64::from(b));
        }
    }
    keys.sort_unstable();
    keys
}

/// The length of each run of equal keys in `keys` (sorted).
fn run_lengths(keys: &[u64]) -> impl Iterator<Item = (u64, usize)> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        if start >= keys.len() {
            return None;
        }
        let key = keys[start];
        let mut end = start + 1;
        while end < keys.len() && keys[end] == key {
            end += 1;
        }
        let length = end - start;
        start = end;
        Some((key, length))
    })
}

/// Finds every open-edge loop in the mesh. An edge shared by exactly one triangle is a boundary
/// edge; boundary edges are grouped into loops by connectivity (two boundary edges are in the
/// same loop if they share a vertex, transitively).
pub fn open_edge_loops(mesh: &TriangleMesh) -> Vec<OpenEdgeLoop> {
    open_edge_loops_from_keys(&sorted_edge_keys(mesh))
}

fn open_edge_loops_from_keys(keys: &[u64]) -> Vec<OpenEdgeLoop> {
    let boundary_edges: Vec<(u32, u32)> = run_lengths(keys)
        .filter(|&(_, count)| count == 1)
        .map(|(key, _)| ((key >> 32) as u32, key as u32))
        .collect();

    // Adjacency: vertex -> the indices (into `boundary_edges`) of the boundary edges touching
    // it, built once. Each vertex also gets a cursor into its own list that only ever moves
    // forward, skipping consumed edges in place rather than removing them. Every boundary edge
    // is skipped past at most twice in total (once from each endpoint's cursor) regardless of
    // how many times its vertex is otherwise visited, so a vertex where many boundary edges
    // meet (a degenerate or crafted input) can't force the walk past O(E) total work — unlike a
    // hash-set `remove`/iterate approach, whose worst-case cost depends on the table's internal
    // layout after many removals.
    let mut adjacency: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, &(a, b)) in boundary_edges.iter().enumerate() {
        adjacency.entry(a).or_default().push(i);
        adjacency.entry(b).or_default().push(i);
    }
    let mut cursor: HashMap<u32, usize> = HashMap::new();

    // A simple hole's boundary touches exactly two boundary edges at every vertex. A vertex
    // touched by more than two (or by one) is a non-manifold junction — e.g. two separate holes
    // that happen to share one corner vertex — where pure connectivity can't say which edge
    // continues which loop. Walking through such a vertex by picking an arbitrary unconsumed
    // edge would splice unrelated loops together and silently hand repair() a bogus ring to
    // fan-triangulate. `degree` lets the walk stop at a junction instead of guessing.
    let degree = |v: u32| -> usize { adjacency.get(&v).map(|e| e.len()).unwrap_or(0) };

    // Advances `vertex`'s cursor past any already-consumed edges and returns the next
    // unconsumed edge index touching it, or `None` if it has none left.
    fn next_unconsumed_edge(
        vertex: u32,
        adjacency: &HashMap<u32, Vec<usize>>,
        cursor: &mut HashMap<u32, usize>,
        consumed: &[bool],
    ) -> Option<usize> {
        let edges = adjacency.get(&vertex)?;
        let pos = cursor.entry(vertex).or_insert(0);
        while *pos < edges.len() {
            let idx = edges[*pos];
            if !consumed[idx] {
                return Some(idx);
            }
            *pos += 1;
        }
        None
    }

    let mut consumed = vec![false; boundary_edges.len()];
    let mut loops = Vec::new();

    for start_idx in 0..boundary_edges.len() {
        if consumed[start_idx] {
            continue;
        }

        // Walk the boundary in order: a simple hole's boundary has exactly two boundary
        // edges touching each vertex, so from the current vertex, following whichever
        // incident edge remains unconsumed (the one we arrived on is already marked
        // consumed) traces the loop in order — needed for repair's fan triangulation,
        // which assumes an ordered ring, not an arbitrary vertex set.
        let (start_a, start_b) = boundary_edges[start_idx];
        consumed[start_idx] = true;
        let mut ordered = vec![start_a, start_b];
        let mut current = start_b;
        let mut closed = false;

        // Only extend past the seed edge while both of its own endpoints are simple
        // (degree-2) vertices — a seed edge touching a junction is recorded as its own
        // short, unclosed loop rather than guessed at.
        if degree(start_a) == 2 && degree(start_b) == 2 {
            loop {
                let next_idx = next_unconsumed_edge(current, &adjacency, &mut cursor, &consumed);
                match next_idx {
                    Some(idx) => {
                        consumed[idx] = true;
                        let (a, b) = boundary_edges[idx];
                        let next_vertex = if a == current { b } else { a };
                        if next_vertex == start_a {
                            closed = true;
                            break; // loop closed
                        }
                        if degree(next_vertex) != 2 {
                            // Stepping onto `next_vertex` would mean continuing the walk
                            // through a junction shared with another loop — stop here
                            // instead of picking one of its edges arbitrarily.
                            break;
                        }
                        ordered.push(next_vertex);
                        current = next_vertex;
                    }
                    None => break, // open chain (shouldn't happen for a simple hole) — stop here
                }
            }
        }

        loops.push(OpenEdgeLoop {
            vertices: ordered,
            closed,
        });
    }

    loops
}

/// GEO-06: the full watertight report — open-edge loops, non-manifold edges (shared by more
/// than two triangles) and self-intersecting triangle pairs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatertightReport {
    pub open_edge_loops: usize,
    pub non_manifold_edges: usize,
    pub self_intersections: usize,
}

/// GEO-06: runs every watertight check on `mesh`. The two edge checks share one sorted list of
/// edges.
pub fn watertight_report(mesh: &TriangleMesh) -> WatertightReport {
    let keys = sorted_edge_keys(mesh);
    WatertightReport {
        open_edge_loops: open_edge_loops_from_keys(&keys).len(),
        non_manifold_edges: non_manifold_in_keys(&keys),
        self_intersections: self_intersecting_pairs(mesh),
    }
}

/// GEO-06: edges shared by more than two triangles.
pub fn non_manifold_edges(mesh: &TriangleMesh) -> usize {
    non_manifold_in_keys(&sorted_edge_keys(mesh))
}

fn non_manifold_in_keys(keys: &[u64]) -> usize {
    run_lengths(keys).filter(|&(_, count)| count > 2).count()
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// Whether two triangles overlap with positive depth along every separating-axis candidate
/// (both normals, the nine edge-pair crosses, and — for coplanar triangles — the in-plane edge
/// normals). Triangles that only touch (zero depth, within `eps`) do not count.
fn triangles_intersect(t: [V3; 3], u: [V3; 3], eps: f64) -> bool {
    let et = [sub(t[1], t[0]), sub(t[2], t[1]), sub(t[0], t[2])];
    let eu = [sub(u[1], u[0]), sub(u[2], u[1]), sub(u[0], u[2])];
    let nt = cross(et[0], et[1]);
    let nu = cross(eu[0], eu[1]);
    let mut axes = vec![nt, nu];
    for a in et {
        for b in eu {
            axes.push(cross(a, b));
        }
    }
    for e in et {
        axes.push(cross(nt, e));
    }
    for e in eu {
        axes.push(cross(nu, e));
    }
    for axis in axes {
        let len = dot(axis, axis).sqrt();
        if len < 1e-30 {
            continue;
        }
        let axis = [axis[0] / len, axis[1] / len, axis[2] / len];
        let (mut t_min, mut t_max) = (f64::MAX, f64::MIN);
        for p in t {
            let d = dot(p, axis);
            t_min = t_min.min(d);
            t_max = t_max.max(d);
        }
        let (mut u_min, mut u_max) = (f64::MAX, f64::MIN);
        for p in u {
            let d = dot(p, axis);
            u_min = u_min.min(d);
            u_max = u_max.max(d);
        }
        if t_max <= u_min + eps || u_max <= t_min + eps {
            return false;
        }
    }
    true
}

/// GEO-06: pairs of triangles that pass through each other. Triangles sharing a vertex are
/// neighbours and are not compared. Candidate pairs come from a uniform grid over the
/// triangles' bounding boxes, so the cost grows with the triangle count, not its square.
pub fn self_intersecting_pairs(mesh: &TriangleMesh) -> usize {
    let n = mesh.triangles.len();
    if n < 2 {
        return 0;
    }
    let point = |i: u32| {
        let v = mesh.vertices[i as usize];
        [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
    };
    let tris: Vec<[V3; 3]> = mesh
        .triangles
        .iter()
        .map(|t| [point(t[0]), point(t[1]), point(t[2])])
        .collect();
    let boxes: Vec<(V3, V3)> = tris
        .iter()
        .map(|t| {
            let mut lo = t[0];
            let mut hi = t[0];
            for p in &t[1..] {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            (lo, hi)
        })
        .collect();
    let (mut lo, mut hi) = boxes[0];
    for (a, b) in &boxes {
        for k in 0..3 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(b[k]);
        }
    }
    let extent = (0..3).map(|k| hi[k] - lo[k]).fold(0.0_f64, f64::max);
    if extent <= 0.0 {
        return 0;
    }
    let eps = extent * 1e-9;
    // About one triangle per cell on average, capped so the grid stays small.
    let per_axis = (n as f64).cbrt().ceil().clamp(1.0, 256.0);
    let cell = extent / per_axis;
    let index =
        |x: f64, k: usize| (((x - lo[k]) / cell).floor().max(0.0) as i64).min(per_axis as i64 - 1);
    // The grid as a flat list of (cell, triangle) entries sorted by cell: no per-cell
    // allocation, and a run of equal cells is one cell's members (GEO-16: 10 million triangles).
    let per = per_axis as i64;
    let cell_id = |c: [i64; 3]| ((c[0] * per + c[1]) * per + c[2]) as u64;
    let mut entries: Vec<(u64, u32)> = Vec::with_capacity(n + n / 2);
    for (i, (a, b)) in boxes.iter().enumerate() {
        let (i0, i1) = (
            [index(a[0], 0), index(a[1], 1), index(a[2], 2)],
            [index(b[0], 0), index(b[1], 1), index(b[2], 2)],
        );
        for x in i0[0]..=i1[0] {
            for y in i0[1]..=i1[1] {
                for z in i0[2]..=i1[2] {
                    entries.push((cell_id([x, y, z]), i as u32));
                }
            }
        }
    }
    entries.sort_unstable();
    // Cell boundaries, then the cells shared out over the machine's cores.
    let mut starts = vec![0usize];
    for k in 1..entries.len() {
        if entries[k].0 != entries[k - 1].0 {
            starts.push(k);
        }
    }
    starts.push(entries.len());
    let cells = starts.len() - 1;
    let threads = std::thread::available_parallelism()
        .map_or(1, |t| t.get())
        .min(cells.max(1));
    let chunk = cells.div_ceil(threads).max(1);
    let count_cells = |from: usize, to: usize| -> usize {
        let mut count = 0;
        for cell in from..to {
            let members = &entries[starts[cell]..starts[cell + 1]];
            let key = members[0].0;
            for (m, &(_, i)) in members.iter().enumerate() {
                let i = i as usize;
                for &(_, j) in &members[m + 1..] {
                    let j = j as usize;
                    let (a, b) = (&boxes[i], &boxes[j]);
                    if (0..3).any(|k| a.1[k] < b.0[k] || b.1[k] < a.0[k]) {
                        continue;
                    }
                    // Count each pair once: in the cell holding the low corner of the box overlap.
                    let corner = [
                        index(a.0[0].max(b.0[0]), 0),
                        index(a.0[1].max(b.0[1]), 1),
                        index(a.0[2].max(b.0[2]), 2),
                    ];
                    if cell_id(corner) != key {
                        continue;
                    }
                    let (ti, tj) = (mesh.triangles[i], mesh.triangles[j]);
                    if ti.iter().any(|v| tj.contains(v)) {
                        continue;
                    }
                    if triangles_intersect(tris[i], tris[j], eps) {
                        count += 1;
                    }
                }
            }
        }
        count
    };
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (from, to) = (t * chunk, ((t + 1) * chunk).min(cells));
                let count_cells = &count_cells;
                scope.spawn(move || count_cells(from, to.max(from)))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::TriangleMesh;

    fn closed_tetrahedron() -> TriangleMesh {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let triangles = vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// A clean, closed mesh has zero open-edge loops (the "clean sphere reports zero" case).
    #[test]
    fn test_closed_mesh_reports_zero_loops() {
        let mesh = closed_tetrahedron();
        assert_eq!(open_edge_loops(&mesh).len(), 0);
    }

    /// TOR-01-aTvQGp0: a mesh with 5 disjoint single-triangle holes reports exactly 5
    /// open-edge loops (one per removed triangle's exposed boundary).
    #[test]
    fn test_five_injected_holes_report_five_loops() {
        let mut mesh = closed_tetrahedron();
        // Remove one face to inject one hole in the tetrahedron, then build 4 more fully
        // disjoint single-triangle "sheets" (not watertight at all, each a lone triangle),
        // so the total open-edge-loop count across the whole mesh is exactly 5: 1 from the
        // tetrahedron's missing face, plus 4 lone triangles whose 3 edges each merge into a
        // single boundary loop (they don't share vertices with anything else).
        mesh.triangles.remove(3); // drop triangle [1, 3, 2] -> opens one hole

        let mut next_vertex = mesh.vertices.len() as u32;
        for i in 0..4 {
            let base = [100.0 + i as f32 * 10.0, 0.0, 0.0];
            mesh.vertices.push(base);
            mesh.vertices.push([base[0] + 1.0, base[1], base[2]]);
            mesh.vertices.push([base[0], base[1] + 1.0, base[2]]);
            mesh.triangles
                .push([next_vertex, next_vertex + 1, next_vertex + 2]);
            next_vertex += 3;
        }

        let loops = open_edge_loops(&mesh);
        assert_eq!(
            loops.len(),
            5,
            "expected 5 open-edge loops, got {}",
            loops.len()
        );
    }

    /// Two holes that share exactly one corner vertex must not be spliced into one bogus loop.
    /// The shared vertex has 4 boundary edges touching it (a non-manifold junction), so the walk
    /// must stop there rather than guessing which hole continues. `boundary_edges`' own order
    /// comes from draining a `HashMap` (unspecified between runs), so this asserts only the
    /// invariants that must hold regardless of that order, not an exact loop count/partition.
    #[test]
    fn test_two_holes_sharing_a_vertex_are_not_spliced_into_one_loop() {
        let vertices = vec![
            [0.0, 0.0, 0.0], // 0
            [1.0, 0.0, 0.0], // 1
            [0.0, 1.0, 0.0], // 2 (unused corner of triangle A's hole)
            [1.0, 1.0, 0.0], // 3 (shared junction)
            [2.0, 1.0, 0.0], // 4
            [2.0, 2.0, 0.0], // 5 (unused corner of triangle B's hole)
        ];
        // Two single-triangle "sheets" (not a closed solid) that touch only at vertex 3 — every
        // edge of both triangles is a boundary edge, and vertex 3 has 4 of them.
        let triangles = vec![[0, 1, 3], [3, 4, 5]];
        let mesh = TriangleMesh {
            vertices,
            triangles,
        };

        let loops = open_edge_loops(&mesh);

        // The two triangles can never be walked into a single loop that crosses vertex 3: at
        // least the "far" vertices of each triangle (1 and 4, each two steps from the junction)
        // must end up in different loop entries.
        let loop_of =
            |v: u32| -> Option<usize> { loops.iter().position(|l| l.vertices.contains(&v)) };
        assert_ne!(
            loop_of(1),
            loop_of(4),
            "vertices from the two different triangles ended up in the same loop: {:?}",
            loops
        );
        // Nothing closed into a usable ring — a closed loop here would mean repair fan-
        // triangulates a chain that crossed the junction, silently corrupting the mesh.
        for loop_ in &loops {
            assert!(
                !loop_.closed,
                "a loop touching the shared junction closed, which can only happen by \
                 incorrectly walking through it: {:?}",
                loop_
            );
        }
    }

    /// GEO-06: a closed cube has no open edges, no non-manifold edges and no
    /// self-intersections; a second cube pushed into it adds intersecting pairs; a fin glued
    /// onto one edge makes it non-manifold.
    #[test]
    fn test_geo_06_non_manifold_and_self_intersection_report() {
        fn cube(offset: [f32; 3], base: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
            let v: Vec<[f32; 3]> = (0..8)
                .map(|i| {
                    [
                        offset[0] + (i & 1) as f32,
                        offset[1] + ((i >> 1) & 1) as f32,
                        offset[2] + ((i >> 2) & 1) as f32,
                    ]
                })
                .collect();
            let quads = [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ];
            let mut t = Vec::new();
            for q in quads {
                t.push([base + q[0], base + q[1], base + q[2]]);
                t.push([base + q[0], base + q[2], base + q[3]]);
            }
            (v, t)
        }
        let (v, t) = cube([0.0; 3], 0);
        let one = TriangleMesh {
            vertices: v.clone(),
            triangles: t.clone(),
        };
        assert_eq!(watertight_report(&one), WatertightReport::default());

        let (v2, t2) = cube([0.5, 0.5, 0.5], 8);
        let two = TriangleMesh {
            vertices: [v.clone(), v2].concat(),
            triangles: [t.clone(), t2].concat(),
        };
        let report = watertight_report(&two);
        assert_eq!(report.open_edge_loops, 0);
        assert_eq!(report.non_manifold_edges, 0);
        assert!(report.self_intersections > 0, "{report:?}");

        // Two separate cubes that only touch face to face do not intersect.
        let (v3, t3) = cube([1.0, 0.0, 0.0], 8);
        let touching = TriangleMesh {
            vertices: [v.clone(), v3].concat(),
            triangles: [t.clone(), t3].concat(),
        };
        assert_eq!(self_intersecting_pairs(&touching), 0);

        // A fin on edge 0-1 (a third triangle on that edge).
        let mut fin = one.clone();
        fin.vertices.push([0.5, -1.0, 0.0]);
        fin.triangles.push([0, 1, 8]);
        assert_eq!(non_manifold_edges(&fin), 1);
    }

    /// GEO-06.2: a clean UV sphere (about 80,000 triangles) reports zero of everything, and
    /// the self-intersection search stays fast.
    #[test]
    fn test_geo_06_clean_sphere_reports_nothing() {
        let (rings, segments) = (200u32, 200u32);
        let mut vertices = vec![[0.0f32, 0.0, 1.0]];
        for r in 1..rings {
            let theta = std::f32::consts::PI * r as f32 / rings as f32;
            for s in 0..segments {
                let phi = 2.0 * std::f32::consts::PI * s as f32 / segments as f32;
                vertices.push([
                    theta.sin() * phi.cos(),
                    theta.sin() * phi.sin(),
                    theta.cos(),
                ]);
            }
        }
        vertices.push([0.0, 0.0, -1.0]);
        let south = vertices.len() as u32 - 1;
        let at = |r: u32, s: u32| 1 + (r - 1) * segments + s % segments;
        let mut triangles = Vec::new();
        for s in 0..segments {
            triangles.push([0, at(1, s), at(1, s + 1)]);
            triangles.push([south, at(rings - 1, s + 1), at(rings - 1, s)]);
        }
        for r in 1..rings - 1 {
            for s in 0..segments {
                triangles.push([at(r, s), at(r + 1, s), at(r + 1, s + 1)]);
                triangles.push([at(r, s), at(r + 1, s + 1), at(r, s + 1)]);
            }
        }
        let mesh = TriangleMesh {
            vertices,
            triangles,
        };
        let started = std::time::Instant::now();
        assert_eq!(watertight_report(&mesh), WatertightReport::default());
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }
}
