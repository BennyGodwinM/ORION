//! Geometry test fixtures shared by this crate's tests and the app's screen tests.
//!
//! `two_overlapping_parts_with_gaps_stl` is the TOR-01-puC1MPt Given: an ASCII STL (units: mm)
//! of two interpenetrating 4 mm boxes, the first missing its bottom face (a gap Repair *can*
//! close by fan triangulation), with three coplanar sliver "flap" triangles — the kind of
//! overlapping debris a bad CAD export leaves — each adding one open edge whose two ends touch
//! no other open edge. Those three open edges are not rings `Repair` can fill (the watertight
//! walk cannot trace them into a closed loop), so after `Repair` exactly 3 open-edge loops
//! remain, deterministically.

use crate::mesh::TriangleMesh;

/// A box of edge `size` at `origin`: 8 corners in the order `[x,y,z]`, `[x+1,..]`, … as in
/// `mesh.rs`'s unit cube, and its 12 outward-wound triangles keyed by face.
fn box_corners(origin: [f32; 3], size: f32) -> [[f32; 3]; 8] {
    let [x, y, z] = origin;
    [
        [x, y, z],
        [x + size, y, z],
        [x + size, y + size, z],
        [x, y + size, z],
        [x, y, z + size],
        [x + size, y, z + size],
        [x + size, y + size, z + size],
        [x, y + size, z + size],
    ]
}

const BOTTOM: [[usize; 3]; 2] = [[0, 1, 2], [0, 2, 3]];
const SIDES_AND_TOP: [[usize; 3]; 10] = [
    [4, 6, 5],
    [4, 7, 6],
    [0, 5, 1],
    [0, 4, 5],
    [3, 2, 6],
    [3, 6, 7],
    [0, 3, 7],
    [0, 7, 4],
    [1, 5, 6],
    [1, 6, 2],
];
/// A sliver over the top face (`4-6` is the face's own diagonal): its edges `5-4` and `4-7`
/// coincide with existing ones (now shared three ways), and `5-7` is a new open edge.
const TOP_FLAP: [usize; 3] = [5, 4, 7];
/// The same over the bottom face (diagonal `0-2`): new open edge `1-3`.
const BOTTOM_FLAP: [usize; 3] = [1, 0, 3];

// not-ui-text-block: STL file
fn facet(out: &mut String, corners: &[[f32; 3]; 8], tri: [usize; 3]) {
    out.push_str("facet normal 0 0 0\n  outer loop\n");
    for i in tri {
        let v = corners[i];
        out.push_str(&format!("    vertex {} {} {}\n", v[0], v[1], v[2]));
    }
    out.push_str("  endloop\nendfacet\n");
}

/// The TOR-01-puC1MPt fixture as ASCII STL text (see the module doc).
// not-ui-text-block: STL file
pub fn two_overlapping_parts_with_gaps_stl() -> String {
    let mut out = String::from("solid two_parts\n");
    // Part A: 4 mm box at the origin, bottom face missing, one flap on top.
    let a = box_corners([0.0, 0.0, 0.0], 4.0);
    for tri in SIDES_AND_TOP {
        facet(&mut out, &a, tri);
    }
    facet(&mut out, &a, TOP_FLAP);
    // Part B: a closed 4 mm box overlapping A by 0.5 mm in x (offset in y/z so no corner
    // coincides with A's), with a flap on its top and its bottom.
    let b = box_corners([3.5, 0.25, 0.25], 4.0);
    for tri in BOTTOM.into_iter().chain(SIDES_AND_TOP) {
        facet(&mut out, &b, tri);
    }
    facet(&mut out, &b, TOP_FLAP);
    facet(&mut out, &b, BOTTOM_FLAP);
    out.push_str("endsolid two_parts\n");
    out
}

/// The TOR-01-puC1MPt fixture, parsed (vertices welded exactly as the importer does).
pub fn two_overlapping_parts_with_gaps() -> TriangleMesh {
    crate::stl::parse_bytes(two_overlapping_parts_with_gaps_stl().as_bytes())
        .expect("the fixture is valid ASCII STL")
}

/// A unit cube at the origin: 8 vertices, 12 outward-wound triangles.
pub fn unit_cube() -> TriangleMesh {
    let vertices = box_corners([0.0; 3], 1.0).to_vec();
    let triangles = BOTTOM
        .into_iter()
        .chain(SIDES_AND_TOP)
        .map(|t| t.map(|i| i as u32))
        .collect();
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// A sphere of radius `r` centred at the origin: an icosahedron split `levels` times (each
/// triangle into four) with every vertex pushed out to the sphere. Outward-wound, closed.
pub fn icosphere(r: f32, levels: u32) -> TriangleMesh {
    let t = (1.0 + 5.0_f64.sqrt()) / 2.0;
    let mut vertices: Vec<[f64; 3]> = vec![
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ];
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let unit = |p: [f64; 3]| {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        [p[0] / l, p[1] / l, p[2] / l]
    };
    for v in &mut vertices {
        *v = unit(*v);
    }
    for _ in 0..levels {
        let mut midpoints = std::collections::HashMap::new();
        let mut mid = |a: u32, b: u32, vertices: &mut Vec<[f64; 3]>| -> u32 {
            let key = (a.min(b), a.max(b));
            *midpoints.entry(key).or_insert_with(|| {
                let (p, q) = (vertices[a as usize], vertices[b as usize]);
                vertices.push(unit([
                    (p[0] + q[0]) / 2.0,
                    (p[1] + q[1]) / 2.0,
                    (p[2] + q[2]) / 2.0,
                ]));
                (vertices.len() - 1) as u32
            })
        };
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let ab = mid(a, b, &mut vertices);
            let bc = mid(b, c, &mut vertices);
            let ca = mid(c, a, &mut vertices);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        triangles = next;
    }
    TriangleMesh {
        vertices: vertices
            .into_iter()
            .map(|p| [p[0] as f32 * r, p[1] as f32 * r, p[2] as f32 * r])
            .collect(),
        triangles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture's Given holds: 4 open-edge loops on import (the gap plus three flap edges),
    /// and exactly 3 after Repair, which can only close the gap.
    #[test]
    fn test_fixture_has_three_open_loops_after_repair() {
        let mut mesh = two_overlapping_parts_with_gaps();
        assert_eq!(crate::watertight::open_edge_loops(&mesh).len(), 4);
        let report = crate::repair::repair(&mut mesh);
        assert_eq!(report.loops_fixed, 1);
        assert_eq!(report.remaining_open_loops, 3);
    }
}
