//! Repair (GEO-07): removes degenerate and duplicate triangles, makes the winding consistent
//! (and outward), and closes open-edge loops by fan-triangulating them. Reports each fix's
//! count and the resulting volume change. TOR-01-Qok6h54.

use crate::mesh::TriangleMesh;
use crate::watertight::{open_edge_loops, OpenEdgeLoop};
use std::collections::{HashMap, HashSet, VecDeque};

/// A triangle whose area is below this fraction of its longest edge squared (a height of a
/// millionth of its length) is degenerate: zero area up to the rounding of `f32` coordinates.
const DEGENERATE_RELATIVE_AREA: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RepairReport {
    pub loops_fixed: usize,
    /// Triangles removed because another triangle has the same three vertices (in any order).
    #[serde(default)]
    pub duplicates_removed: usize,
    /// Triangles removed for a repeated vertex or an area of (nearly) zero.
    #[serde(default)]
    pub degenerates_removed: usize,
    /// Triangles whose winding was reversed to make normals consistent and outward.
    #[serde(default)]
    pub normals_flipped: usize,
    pub volume_before: f64,
    pub volume_after: f64,
    pub remaining_open_loops: usize,
}

impl RepairReport {
    /// Percent change between `volume_before` and `volume_after`. When `volume_before` is zero
    /// (plausible for a mesh that was never watertight — the signed-tetrahedron-sum trick is
    /// only guaranteed meaningful for a closed mesh, so several open sheets can cancel out to
    /// ~0), a relative percentage is undefined; this reports `0.0` only if `volume_after` is
    /// also zero (no change happened) and `f64::INFINITY` otherwise, rather than silently
    /// claiming "0% change" when the volume may have grown from nothing to something.
    pub fn volume_change_percent(&self) -> f64 {
        if self.volume_before == 0.0 {
            if self.volume_after == 0.0 {
                0.0
            } else {
                f64::INFINITY
            }
        } else {
            ((self.volume_after - self.volume_before) / self.volume_before).abs() * 100.0
        }
    }
}

/// Closes one open-edge loop by fan-triangulating it from its first vertex — valid for a
/// roughly planar or convex hole (the common case for a small injected hole); appends the new
/// triangles to the mesh in place.
///
/// A loop that isn't `closed` (the watertight walk stopped at a non-manifold junction instead
/// of tracing a full ring) is not a safe shape to fan-triangulate — fanning a partial chain
/// would connect vertices that don't actually bound one hole. Such loops are left untouched and
/// still count against `remaining_open_loops` after repair.
pub fn close_loop(mesh: &mut TriangleMesh, loop_: &OpenEdgeLoop) {
    let Some(ordered) = cap_order(mesh, loop_) else {
        return;
    };
    let anchor = ordered[0];
    for i in 1..(ordered.len() - 1) {
        mesh.triangles.push([anchor, ordered[i], ordered[i + 1]]);
    }
}

/// The loop's vertices in the order a cap must cross them, or `None` for a loop that is not a
/// closed ring of at least three vertices.
fn cap_order(mesh: &TriangleMesh, loop_: &OpenEdgeLoop) -> Option<Vec<u32>> {
    if !loop_.closed || loop_.vertices.len() < 3 {
        return None;
    }
    let verts = &loop_.vertices;
    // The loop's direction comes from the order boundary edges were found in, not from the
    // surface. The cap must cross each boundary edge opposite to the triangle that already
    // owns it, or its normals point inward and it subtracts its area's worth of volume. If a
    // triangle already runs verts[0] -> verts[1], walk the loop the other way.
    let (a, b) = (verts[0], verts[1]);
    let owner_runs_forward = mesh
        .triangles
        .iter()
        .any(|t| (0..3).any(|k| t[k] == a && t[(k + 1) % 3] == b));
    Some(if owner_runs_forward {
        verts.iter().rev().copied().collect()
    } else {
        verts.clone()
    })
}

/// The reference volume for the report's "before": the open mesh with each closed loop capped
/// by a fan around the loop's own centroid (flat for a flat hole). It does not depend on where
/// the part sits or how many holes there are, so the volume change measures only how far the
/// real cap departs from that reference.
fn reference_capped_volume(mesh: &TriangleMesh, loops: &[OpenEdgeLoop], apex: [f64; 3]) -> f64 {
    let mut capped = mesh.clone();
    for loop_ in loops {
        let Some(ordered) = cap_order(mesh, loop_) else {
            continue;
        };
        let mut c = [0.0_f32; 3];
        for &v in &ordered {
            let p = mesh.vertices[v as usize];
            for (ck, pk) in c.iter_mut().zip(p) {
                *ck += pk / ordered.len() as f32;
            }
        }
        capped.vertices.push(c);
        let centre = (capped.vertices.len() - 1) as u32;
        for i in 0..ordered.len() {
            capped
                .triangles
                .push([centre, ordered[i], ordered[(i + 1) % ordered.len()]]);
        }
    }
    capped.volume_magnitude_about(apex)
}

/// Finds and closes every open-edge loop in the mesh, returning a report of what changed.
/// Re-runs the watertight check afterward so `remaining_open_loops` reflects reality rather
/// than an assumption that fan triangulation always succeeds.
pub fn repair(mesh: &mut TriangleMesh) -> RepairReport {
    weld_coincident_vertices(mesh);
    let degenerates_removed = remove_degenerate_triangles(mesh);
    let duplicates_removed = remove_duplicate_triangles(mesh);
    let cleaned = mesh.triangles.clone();
    // Consistent winding first: a hole's cap takes its direction from the triangle beside it.
    orient_consistently(mesh);

    let loops = open_edge_loops(mesh);
    let loops_fixed = loops.iter().filter(|l| l.closed).count();
    // An open mesh has no well-defined volume: the signed-tetrahedron sum depends on the apex
    // it is taken from. "Before" is therefore the volume with every hole capped by a fan around
    // its own centroid (see `reference_capped_volume`), so a perfect repair of flat holes reports
    // ~0% change wherever the part sits and however many holes it has.
    let apex = hole_rim_centroid(mesh, &loops);
    let volume_before = reference_capped_volume(mesh, &loops, apex);

    for loop_ in &loops {
        close_loop(mesh, loop_);
    }

    // A mesh that was open before may be closed now; make a closed, inside-out one outward.
    orient_consistently(mesh);
    let normals_flipped = cleaned
        .iter()
        .zip(&mesh.triangles)
        .filter(|(before, after)| !same_winding(before, after))
        .count();

    let volume_after = mesh.volume_magnitude_about(apex);
    let remaining_open_loops = open_edge_loops(mesh).len();

    RepairReport {
        duplicates_removed,
        degenerates_removed,
        normals_flipped,
        loops_fixed,
        volume_before,
        volume_after,
        remaining_open_loops,
    }
}

/// True when `b` is `a` with the same cyclic vertex order (not mirrored).
fn same_winding(a: &[u32; 3], b: &[u32; 3]) -> bool {
    (0..3).any(|k| a[k] == b[0] && a[(k + 1) % 3] == b[1] && a[(k + 2) % 3] == b[2])
}

/// Merges vertices at exactly the same position, so triangles of an unwelded mesh share edges.
fn weld_coincident_vertices(mesh: &mut TriangleMesh) {
    let mut first: HashMap<[u32; 3], u32> = HashMap::new();
    let remap: Vec<u32> = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            // `+ 0.0` folds -0.0 into 0.0 so both weld.
            let key = v.map(|c| (c + 0.0).to_bits());
            *first.entry(key).or_insert(i as u32)
        })
        .collect();
    for t in &mut mesh.triangles {
        *t = t.map(|i| remap[i as usize]);
    }
}

/// True when the triangle has (nearly) no area relative to its longest edge.
fn is_zero_area(mesh: &TriangleMesh, t: &[u32; 3]) -> bool {
    let p = |i: u32| mesh.vertices[i as usize].map(f64::from);
    let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
    let sub = |x: [f64; 3], y: [f64; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let (u, v, w) = (sub(b, a), sub(c, a), sub(c, b));
    let sq = |x: [f64; 3]| x[0] * x[0] + x[1] * x[1] + x[2] * x[2];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let area = 0.5 * sq(n).sqrt();
    let longest_sq = sq(u).max(sq(v)).max(sq(w));
    area <= DEGENERATE_RELATIVE_AREA * longest_sq
}

/// Removes triangles with a repeated vertex or (nearly) zero area; returns how many.
fn remove_degenerate_triangles(mesh: &mut TriangleMesh) -> usize {
    let before = mesh.triangles.len();
    let triangles = std::mem::take(&mut mesh.triangles);
    mesh.triangles = triangles
        .into_iter()
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && !is_zero_area(mesh, t))
        .collect();
    before - mesh.triangles.len()
}

/// Removes triangles whose vertex set repeats an earlier triangle's, whatever the order;
/// returns how many.
fn remove_duplicate_triangles(mesh: &mut TriangleMesh) -> usize {
    let before = mesh.triangles.len();
    let mut seen = HashSet::new();
    mesh.triangles.retain(|t| {
        let mut key = *t;
        key.sort_unstable();
        seen.insert(key)
    });
    before - mesh.triangles.len()
}

/// Makes the winding consistent across every manifold edge (two triangles), by a breadth-first
/// walk from one triangle of each connected piece; then reverses a whole piece that is closed
/// and encloses a negative signed volume (inside out).
fn orient_consistently(mesh: &mut TriangleMesh) {
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut visited = vec![false; mesh.triangles.len()];
    for seed in 0..mesh.triangles.len() {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        let mut piece = vec![seed];
        let mut queue = VecDeque::from([seed]);
        let mut closed = true;
        while let Some(i) = queue.pop_front() {
            let t = mesh.triangles[i];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let users = &edges[&(a.min(b), a.max(b))];
                if users.len() != 2 {
                    closed = false;
                    if users.len() > 2 {
                        continue; // non-manifold: no orientation to propagate
                    }
                }
                for &n in users.iter().filter(|&&n| n != i) {
                    if visited[n] {
                        continue;
                    }
                    visited[n] = true;
                    // A neighbour must cross the shared edge the other way (b -> a).
                    let nt = mesh.triangles[n];
                    if (0..3).any(|j| nt[j] == a && nt[(j + 1) % 3] == b) {
                        mesh.triangles[n].swap(1, 2);
                    }
                    piece.push(n);
                    queue.push_back(n);
                }
            }
        }
        if closed && signed_volume(mesh, &piece) < 0.0 {
            for &i in &piece {
                mesh.triangles[i].swap(1, 2);
            }
        }
    }
}

/// Signed volume enclosed by `triangles` (positive when their normals point outward).
fn signed_volume(mesh: &TriangleMesh, triangles: &[usize]) -> f64 {
    triangles
        .iter()
        .map(|&i| {
            let t = mesh.triangles[i];
            let p = |k: usize| mesh.vertices[t[k] as usize].map(f64::from);
            let (a, b, c) = (p(0), p(1), p(2));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

/// Mean position of the vertices on every open-edge loop, or the origin when there are none.
fn hole_rim_centroid(mesh: &TriangleMesh, loops: &[OpenEdgeLoop]) -> [f64; 3] {
    let mut sum = [0.0_f64; 3];
    let mut n = 0usize;
    for v in loops.iter().flat_map(|l| l.vertices.iter()) {
        let p = mesh.vertices[*v as usize];
        for k in 0..3 {
            sum[k] += p[k] as f64;
        }
        n += 1;
    }
    if n == 0 {
        return [0.0; 3];
    }
    sum.map(|s| s / n as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::TriangleMesh;

    fn cube_with_one_hole() -> TriangleMesh {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let mut triangles = vec![
            [0, 1, 2],
            [0, 2, 3], // bottom
            [4, 6, 5],
            [4, 7, 6], // top
            [0, 5, 1],
            [0, 4, 5], // front
            [3, 2, 6],
            [3, 6, 7], // back
            [0, 3, 7],
            [0, 7, 4], // left
            [1, 5, 6],
            [1, 6, 2], // right
        ];
        // Remove one of the 12 triangles to open a single triangular hole.
        triangles.remove(0);
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// TOR-01-Qok6h54: repairing a mesh with one open-edge loop closes it (0 remaining), and
    /// the volume change for a small hole in a unit cube is well under 0.1%.
    #[test]
    fn test_repair_closes_hole_with_small_volume_change() {
        let mut mesh = cube_with_one_hole();
        assert_eq!(
            open_edge_loops(&mesh).len(),
            1,
            "fixture should start with one open loop"
        );

        let report = repair(&mut mesh);

        assert_eq!(report.loops_fixed, 1);
        assert_eq!(report.remaining_open_loops, 0);
        assert!(
            report.volume_change_percent() < 0.1,
            "expected volume change < 0.1%, got {}",
            report.volume_change_percent()
        );
    }

    /// Whichever triangle of the cube is missing, the cap is wound like the surface around it:
    /// the repaired volume is the cube's and every edge is crossed once in each direction.
    #[test]
    fn test_repair_cap_matches_the_surface_winding_for_every_hole() {
        for removed in 0..12 {
            let mut mesh = cube_with_one_hole();
            mesh.triangles.insert(0, [0, 1, 2]); // the full cube again
            let original = mesh.triangles.remove(removed);
            let report = repair(&mut mesh);
            assert_eq!(report.remaining_open_loops, 0, "hole {original:?}");
            // The repaired cube is the unit cube again, and a flat cap over a flat hole is
            // reported as no volume change wherever the hole sits.
            assert!(
                report.volume_change_percent() < 1e-6,
                "hole {original:?}: reported change {}%",
                report.volume_change_percent()
            );
            assert!(
                (mesh.volume_magnitude() - 1.0).abs() < 1e-9,
                "hole {original:?}: repaired volume {}",
                mesh.volume_magnitude()
            );
            let mut directed = std::collections::HashSet::new();
            for t in &mesh.triangles {
                for k in 0..3 {
                    assert!(
                        directed.insert((t[k], t[(k + 1) % 3])),
                        "hole {original:?}: edge {}->{} used twice in one direction",
                        t[k],
                        t[(k + 1) % 3]
                    );
                }
            }
        }
    }

    /// Two holes sharing one vertex (a non-manifold junction) must not be fan-triangulated as
    /// if they were one ring: repair() must leave them open rather than silently splicing and
    /// closing them into corrupted geometry.
    #[test]
    fn test_repair_does_not_splice_holes_sharing_a_junction_vertex() {
        let vertices = vec![
            [0.0, 0.0, 0.0], // 0
            [1.0, 0.0, 0.0], // 1
            [1.0, 1.0, 0.0], // 2 (shared junction)
            [2.0, 1.0, 0.0], // 3
            [2.0, 2.0, 0.0], // 4
        ];
        let triangles = vec![[0, 1, 2], [2, 3, 4]];
        let mut mesh = TriangleMesh {
            vertices,
            triangles,
        };
        let triangle_count_before = mesh.triangles.len();

        let report = repair(&mut mesh);

        assert_eq!(
            report.loops_fixed, 0,
            "a junction-spanning chain must not be counted as a safely-closed loop"
        );
        assert!(
            report.remaining_open_loops > 0,
            "the junction's edges must still be reported open, not silently closed"
        );
        assert_eq!(
            mesh.triangles.len(),
            triangle_count_before,
            "no fan-triangulated triangles should have been added for an unclosed chain"
        );
    }

    /// The reported change does not depend on where the part sits: the same holed cube far from
    /// the origin reports the same ~0% as at the origin (it used to report ~20% for a hole
    /// whose plane missed the origin, and a different figure after a translation).
    #[test]
    fn test_volume_change_percent_is_independent_of_position() {
        let mut mesh = cube_with_one_hole();
        mesh.triangles.insert(0, [0, 1, 2]);
        mesh.triangles.remove(2); // a top triangle: its plane z = 1 misses the origin
        for v in &mut mesh.vertices {
            v[0] += 100.0;
            v[1] -= 50.0;
            v[2] += 25.0;
        }
        let report = repair(&mut mesh);
        assert_eq!(report.remaining_open_loops, 0);
        assert!((report.volume_after - 1.0).abs() < 1e-6);
        assert!(
            report.volume_change_percent() < 1e-4,
            "got {}%",
            report.volume_change_percent()
        );
    }

    /// When `volume_before` is zero but `volume_after` is not, the percent change must not be
    /// masked as 0% — that would hide a real volume change from the user.
    #[test]
    fn test_volume_change_percent_does_not_mask_change_from_zero_before() {
        let report = RepairReport {
            loops_fixed: 1,
            volume_before: 0.0,
            volume_after: 2.5,
            remaining_open_loops: 0,
            ..RepairReport::default()
        };
        assert!(report.volume_change_percent().is_infinite());
    }

    #[test]
    fn test_volume_change_percent_is_zero_when_both_volumes_are_zero() {
        let report = RepairReport {
            loops_fixed: 0,
            volume_before: 0.0,
            volume_after: 0.0,
            remaining_open_loops: 0,
            ..RepairReport::default()
        };
        assert_eq!(report.volume_change_percent(), 0.0);
    }

    /// A sphere (320 triangles) with 5 single-triangle holes, 4 flipped triangles, 3 duplicates
    /// (one wound the other way) and 2 degenerates (a repeated index; a zero-area sliver).
    fn damaged_sphere() -> (TriangleMesh, f64) {
        let mut mesh = crate::fixtures::icosphere(1.0, 2);
        let exact = mesh.volume_magnitude();
        let n = mesh.triangles.len();
        // Flip first (indices before any removal), away from the seed triangle 0.
        for i in [11usize, 90, 170, 250] {
            mesh.triangles[i].swap(1, 2);
        }
        let dups = [mesh.triangles[40], mesh.triangles[120], mesh.triangles[200]];
        // Five triangles that share no vertex with each other, so each hole is its own loop.
        let reserved = [0usize, 11, 40, 90, 120, 170, 200, 250];
        let mut holes: Vec<usize> = Vec::new();
        for i in (5..n).step_by(7) {
            let clashes = |j: usize| {
                mesh.triangles[i]
                    .iter()
                    .any(|v| mesh.triangles[j].contains(v))
            };
            if holes.len() < 5
                && !reserved.contains(&i)
                && !holes.iter().any(|&j| clashes(j))
                && !reserved.iter().any(|&j| clashes(j))
            {
                holes.push(i);
            }
        }
        assert_eq!(holes.len(), 5);
        for &h in holes.iter().rev() {
            mesh.triangles.remove(h);
        }
        assert_eq!(mesh.triangles.len(), n - 5);
        let [a, b, c] = dups;
        mesh.triangles.push(a);
        mesh.triangles.push([b[0], b[2], b[1]]);
        mesh.triangles.push([c[1], c[2], c[0]]);
        let t = mesh.triangles[0];
        mesh.triangles.push([t[0], t[0], t[1]]);
        let mid = {
            let (p, q) = (mesh.vertices[t[0] as usize], mesh.vertices[t[1] as usize]);
            [
                (p[0] + q[0]) / 2.0,
                (p[1] + q[1]) / 2.0,
                (p[2] + q[2]) / 2.0,
            ]
        };
        mesh.vertices.push(mid);
        let m = (mesh.vertices.len() - 1) as u32;
        mesh.triangles.push([t[0], m, t[1]]);
        (mesh, exact)
    }

    /// GEO-07: the 5-hole sphere with flipped, duplicate and degenerate triangles repairs to a
    /// closed surface that passes the GEO-06 check, each fix is counted, and the volume is
    /// within 0.1 % of the original sphere's.
    #[test]
    fn test_geo_07_repair_fixes_holes_normals_duplicates_and_degenerates() {
        let (mut mesh, exact) = damaged_sphere();
        let report = repair(&mut mesh);

        assert_eq!(report.loops_fixed, 5);
        assert_eq!(report.duplicates_removed, 3);
        assert_eq!(report.degenerates_removed, 2);
        assert_eq!(report.normals_flipped, 4);
        assert_eq!(report.remaining_open_loops, 0);
        let check = crate::watertight::watertight_report(&mesh);
        assert_eq!(
            (
                check.open_edge_loops,
                check.non_manifold_edges,
                check.self_intersections
            ),
            (0, 0, 0),
            "{check:?}"
        );
        assert_eq!(mesh.triangles.len(), 320);
        let change = (mesh.volume_magnitude() - exact).abs() / exact * 100.0;
        assert!(change < 0.1, "volume changed by {change}%");
        assert!(report.volume_change_percent() < 0.1);
    }

    /// A closed sphere wound inside out is turned outward, and repairing it again changes nothing.
    #[test]
    fn test_geo_07_inside_out_closed_mesh_is_flipped_outward_once() {
        let mut mesh = crate::fixtures::icosphere(1.0, 1);
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
        let all: Vec<usize> = (0..mesh.triangles.len()).collect();
        assert!(signed_volume(&mesh, &all) < 0.0);
        let report = repair(&mut mesh);
        assert_eq!(report.normals_flipped, 80);
        assert!(signed_volume(&mesh, &all) > 0.0);
        assert_eq!(repair(&mut mesh).normals_flipped, 0);
    }

    /// A project saved before GEO-07 (no fix counts) still loads.
    #[test]
    fn test_geo_07_old_report_json_loads_with_zero_counts() {
        let json =
            r#"{"loops_fixed":2,"volume_before":1.0,"volume_after":1.0,"remaining_open_loops":0}"#;
        let report: RepairReport = serde_json::from_str(json).unwrap();
        assert_eq!(
            report.duplicates_removed + report.degenerates_removed + report.normals_flipped,
            0
        );
    }

    #[test]
    fn test_repair_on_already_closed_mesh_is_a_no_op() {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let triangles = vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]];
        let mut mesh = TriangleMesh {
            vertices,
            triangles,
        };
        let report = repair(&mut mesh);
        assert_eq!(report.loops_fixed, 0);
        assert_eq!(report.remaining_open_loops, 0);
    }
}
