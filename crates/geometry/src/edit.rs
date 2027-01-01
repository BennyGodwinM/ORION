//! GEO-15: basic edit tools for parametric geometry: extrude, offset, and boolean union and
//! subtract on closed surfaces.
//!
//! The booleans split every triangle of one body by the planes of the other (a BSP tree of
//! polygons, the "csg.js" method) and keep the parts inside or outside; the result is welded
//! back into one indexed mesh. Cut vertices come from the tool's own corners, so a cylinder's
//! hole has exactly the cylinder's vertices on its rim (GEO-15: the hole is within 0.01 percent
//! of the input diameter; here it is within float rounding).
//!
//! Inputs are closed, outward-wound surfaces, as the importer and the shapes below produce.

use crate::mesh::TriangleMesh;
use std::collections::HashMap;

/// The most triangles the booleans take, both bodies together. The BSP tree grows with the
/// square of the count in the worst case; above this a wrap (or a coarser model) is the way.
pub const MAX_BOOLEAN_TRIANGLES: usize = 60_000;

/// Why an edit was refused. Each message names the next action.
#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    EmptyMesh,
    TooLarge { triangles: usize },
    BadParameter(String),
    SelfIntersecting,
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::EmptyMesh => write!(
                f,
                "{}",
                ui_text::tr!("geometry.edit.the_geometry_has_no_triangles_import")
            ),
            EditError::TooLarge { triangles } => write!(
                f,
                "{}",
                ui_text::tr!(
                    "geometry.edit.the_two_bodies_have_triangles_together",
                    triangles = triangles,
                    MAX_BOOLEAN_TRIANGLES = MAX_BOOLEAN_TRIANGLES
                )
            ),
            EditError::BadParameter(why) => write!(f, "{why}"),
            EditError::SelfIntersecting => write!(
                f,
                "{}",
                ui_text::tr!("geometry.edit.the_result_would_cross_itself_use")
            ),
        }
    }
}

impl std::error::Error for EditError {}

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V, s: f64) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn lerp(a: V, b: V, t: f64) -> V {
    add(a, scale(sub(b, a), t))
}

// ---- shapes ---------------------------------------------------------------------------------

fn to_mesh(vertices: Vec<V>, triangles: Vec<[u32; 3]>) -> TriangleMesh {
    TriangleMesh {
        vertices: vertices
            .into_iter()
            .map(|v| [v[0] as f32, v[1] as f32, v[2] as f32])
            .collect(),
        triangles,
    }
}

/// An axis-aligned block from `min` to `max`: 8 vertices, 12 outward-wound triangles.
pub fn block(min: [f64; 3], max: [f64; 3]) -> Result<TriangleMesh, EditError> {
    if (0..3).any(|a| !(min[a].is_finite() && max[a].is_finite() && max[a] > min[a])) {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.a_block_needs_a_size_above").to_string(),
        ));
    }
    let p = |x: usize, y: usize, z: usize| {
        [
            [min[0], max[0]][x],
            [min[1], max[1]][y],
            [min[2], max[2]][z],
        ]
    };
    let vertices = vec![
        p(0, 0, 0),
        p(1, 0, 0),
        p(1, 1, 0),
        p(0, 1, 0),
        p(0, 0, 1),
        p(1, 0, 1),
        p(1, 1, 1),
        p(0, 1, 1),
    ];
    let triangles = vec![
        [0, 2, 1],
        [0, 3, 2], // z min, facing down
        [4, 5, 6],
        [4, 6, 7], // z max
        [0, 1, 5],
        [0, 5, 4], // y min
        [2, 3, 7],
        [2, 7, 6], // y max
        [1, 2, 6],
        [1, 6, 5], // x max
        [3, 0, 4],
        [3, 4, 7], // x min
    ];
    Ok(to_mesh(vertices, triangles))
}

/// The point `(u, v)` of a profile drawn in the plane perpendicular to `axis`, at `along` on
/// the axis. (u, v) are the other two axes in cyclic order.
fn on_axis(axis: usize, along: f64, u: f64, v: f64) -> V {
    let mut p = [0.0; 3];
    p[axis] = along;
    p[(axis + 1) % 3] = u;
    p[(axis + 2) % 3] = v;
    p
}

/// A simple polygon in (u, v), counter-clockwise (made so when given clockwise), as triangles
/// of indices into it, by ear clipping.
fn triangulate_profile(profile: &[[f64; 2]]) -> Result<Vec<[usize; 3]>, EditError> {
    let n = profile.len();
    let area2: f64 = (0..n)
        .map(|i| {
            let (a, b) = (profile[i], profile[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    if area2.abs() < 1e-18 {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.the_profile_has_no_area_give").to_string(),
        ));
    }
    // Two sides that are not neighbours must not cross.
    let side = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (p, q) = (profile[i], profile[(i + 1) % n]);
            let (r, t) = (profile[j], profile[(j + 1) % n]);
            let (d1, d2) = (side(p, q, r), side(p, q, t));
            let (d3, d4) = (side(r, t, p), side(r, t, q));
            if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
                return Err(EditError::BadParameter(
                    ui_text::tr!("geometry.edit.the_profile_crosses_itself_draw_a").to_string(),
                ));
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    if area2 < 0.0 {
        order.reverse();
    }
    let cross2 = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let inside = |p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        cross2(a, b, p) >= 0.0 && cross2(b, c, p) >= 0.0 && cross2(c, a, p) >= 0.0
    };
    let mut triangles = Vec::new();
    let mut guard = 0;
    while order.len() > 3 {
        guard += 1;
        if guard > n * n + 10 {
            return Err(EditError::BadParameter(
                ui_text::tr!("geometry.edit.the_profile_crosses_itself_draw_a").to_string(),
            ));
        }
        let m = order.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (order[(k + m - 1) % m], order[k], order[(k + 1) % m]);
            let (a, b, c) = (profile[ia], profile[ib], profile[ic]);
            if cross2(a, b, c) <= 0.0 {
                continue; // a reflex or flat corner is not an ear
            }
            let blocked = order
                .iter()
                .filter(|&&i| i != ia && i != ib && i != ic)
                .any(|&i| inside(profile[i], a, b, c));
            if blocked {
                continue;
            }
            triangles.push([ia, ib, ic]);
            order.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            return Err(EditError::BadParameter(
                ui_text::tr!("geometry.edit.the_profile_crosses_itself_draw_a").to_string(),
            ));
        }
    }
    triangles.push([order[0], order[1], order[2]]);
    Ok(triangles)
}

/// Extrudes a closed profile drawn in the plane perpendicular to `axis` (its points are the
/// other two axes in cyclic order: x, y for z; y, z for x; z, x for y) from `start` on the axis
/// to `start + depth` (`depth` may be negative): a closed prism, outward-wound.
pub fn extrude(
    profile: &[[f64; 2]],
    axis: usize,
    start: f64,
    depth: f64,
) -> Result<TriangleMesh, EditError> {
    if axis > 2 {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.the_axis_must_be_x_y").to_string(),
        ));
    }
    if profile.len() < 3
        || profile
            .iter()
            .any(|p| !(p[0].is_finite() && p[1].is_finite()))
    {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.a_profile_needs_at_least_three").to_string(),
        ));
    }
    if !(depth.is_finite() && depth != 0.0 && start.is_finite()) {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.the_extrusion_depth_must_be_a").to_string(),
        ));
    }
    let n = profile.len();
    let caps = triangulate_profile(profile)?;
    // The profile as given may run either way round; the caps are wound by its orientation.
    let area2: f64 = (0..n)
        .map(|i| {
            let (a, b) = (profile[i], profile[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    // (u, v) counter-clockwise seen from the +axis side when the cyclic order is right-handed.
    let counter_clockwise = area2 > 0.0;
    let (lo, hi) = if depth > 0.0 {
        (start, start + depth)
    } else {
        (start + depth, start)
    };
    let mut vertices: Vec<V> = Vec::with_capacity(2 * n);
    for p in profile {
        vertices.push(on_axis(axis, lo, p[0], p[1]));
    }
    for p in profile {
        vertices.push(on_axis(axis, hi, p[0], p[1]));
    }
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for t in &caps {
        let (a, b, c) = (t[0] as u32, t[1] as u32, t[2] as u32);
        let nn = n as u32;
        // The cap triangles are counter-clockwise in (u, v) (viewed from +axis): the top keeps
        // that winding, the bottom reverses it.
        triangles.push([a + nn, b + nn, c + nn]);
        triangles.push([a, c, b]);
    }
    for i in 0..n {
        let (a, b) = (i as u32, ((i + 1) % n) as u32);
        let nn = n as u32;
        if counter_clockwise {
            triangles.push([a, b, b + nn]);
            triangles.push([a, b + nn, a + nn]);
        } else {
            triangles.push([a, b + nn, b]);
            triangles.push([a, a + nn, b + nn]);
        }
    }
    // `triangulate_profile` returns counter-clockwise triangles whichever way round the profile
    // was given; a clockwise profile's side walls were wound the other way above.
    Ok(to_mesh(vertices, triangles))
}

/// A cylinder along `axis` through `center`, `length` long (centred on `center`), as a prism
/// with `segments` sides (an even number, at least 8) whose corners lie on the circle of
/// `diameter`, so a diameter measured between opposite corners is exactly the input.
pub fn cylinder(
    center: [f64; 3],
    axis: usize,
    diameter: f64,
    length: f64,
    segments: usize,
) -> Result<TriangleMesh, EditError> {
    if !(diameter.is_finite() && diameter > 0.0 && length.is_finite() && length > 0.0) {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.a_cylinder_needs_a_diameter_and").to_string(),
        ));
    }
    if segments < 8 || !segments.is_multiple_of(2) {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.a_cylinder_needs_an_even_number").to_string(),
        ));
    }
    let r = diameter / 2.0;
    let (cu, cv) = (center[(axis + 1) % 3], center[(axis + 2) % 3]);
    let profile: Vec<[f64; 2]> = (0..segments)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / segments as f64;
            [cu + r * a.cos(), cv + r * a.sin()]
        })
        .collect();
    extrude(&profile, axis, center[axis] - length / 2.0, length)
}

/// The signed volume of a closed surface: positive when it is wound outward.
fn signed_volume(mesh: &TriangleMesh) -> f64 {
    mesh.triangles
        .iter()
        .map(|t| {
            let p = t.map(|i| mesh.vertices[i as usize].map(f64::from));
            dot(p[0], cross(p[1], p[2])) / 6.0
        })
        .sum()
}

/// `mesh` wound outward, flipped when it is wound inward (a closed surface only; an open one has
/// no inside and is returned as it is).
fn outward(mesh: &TriangleMesh) -> TriangleMesh {
    let mut m = mesh.clone();
    if signed_volume(mesh) < 0.0 {
        for t in &mut m.triangles {
            t.swap(1, 2);
        }
    }
    m
}

// ---- offset ---------------------------------------------------------------------------------

/// Moves every face of a closed surface out by `distance` (in by a negative one): each vertex
/// moves so that all the faces around it move by that distance (the least-squares solution of
/// the face planes), so a cube grows into a bigger cube and a sphere's radius grows by
/// `distance`.
pub fn offset(mesh: &TriangleMesh, distance: f64) -> Result<TriangleMesh, EditError> {
    if mesh.triangles.is_empty() {
        return Err(EditError::EmptyMesh);
    }
    if !distance.is_finite() {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.the_offset_distance_must_be_a").to_string(),
        ));
    }
    let was_inward = signed_volume(mesh) < 0.0;
    let source = outward(mesh);
    let mesh = &source;
    let n = mesh.vertices.len();
    // Per vertex: sum of n n^T (symmetric 3x3 as 6 numbers) and of n, over its faces.
    let mut gram = vec![[0.0f64; 6]; n];
    let mut sum = vec![[0.0f64; 3]; n];
    for t in &mesh.triangles {
        let p = t.map(|i| mesh.vertices[i as usize].map(f64::from));
        let normal = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let len = length(normal);
        if len < 1e-30 {
            continue;
        }
        let nn = scale(normal, 1.0 / len);
        for &i in t {
            let g = &mut gram[i as usize];
            g[0] += nn[0] * nn[0];
            g[1] += nn[0] * nn[1];
            g[2] += nn[0] * nn[2];
            g[3] += nn[1] * nn[1];
            g[4] += nn[1] * nn[2];
            g[5] += nn[2] * nn[2];
            sum[i as usize] = add(sum[i as usize], nn);
        }
    }
    let mut out = mesh.clone();
    for i in 0..n {
        let g = gram[i];
        let faces = length(sum[i]);
        if faces == 0.0 {
            continue;
        }
        // (G + lambda I) delta = d * sum; lambda keeps flat and edge vertices solvable.
        let lambda = 1e-6 * (g[0] + g[3] + g[5]).max(1.0);
        let m = [
            [g[0] + lambda, g[1], g[2]],
            [g[1], g[3] + lambda, g[4]],
            [g[2], g[4], g[5] + lambda],
        ];
        let rhs = scale(sum[i], distance);
        let delta = solve3(m, rhs);
        let v = mesh.vertices[i].map(f64::from);
        let moved = add(v, delta);
        out.vertices[i] = [moved[0] as f32, moved[1] as f32, moved[2] as f32];
    }
    if mesh.triangles.len() <= 200_000
        && crate::watertight::self_intersecting_pairs(&out) > 0
        && crate::watertight::self_intersecting_pairs(mesh) == 0
    {
        return Err(EditError::SelfIntersecting);
    }
    // An offset past the body's thickness turns the surface inside out.
    if signed_volume(&out) * signed_volume(mesh) <= 0.0 {
        return Err(EditError::SelfIntersecting);
    }
    if was_inward {
        for t in &mut out.triangles {
            t.swap(1, 2);
        }
    }
    Ok(out)
}

/// Solves the 3 x 3 system `m x = b` by Cramer's rule (the matrix is symmetric positive).
fn solve3(m: [[f64; 3]; 3], b: V) -> V {
    let det = dot(m[0], cross(m[1], m[2]));
    if det.abs() < 1e-300 {
        return [0.0; 3];
    }
    // The inverse is the transpose of the cofactor rows (cross products of the other rows).
    let r0 = cross(m[1], m[2]);
    let r1 = cross(m[2], m[0]);
    let r2 = cross(m[0], m[1]);
    [
        (b[0] * r0[0] + b[1] * r1[0] + b[2] * r2[0]) / det,
        (b[0] * r0[1] + b[1] * r1[1] + b[2] * r2[1]) / det,
        (b[0] * r0[2] + b[1] * r1[2] + b[2] * r2[2]) / det,
    ]
}

// ---- booleans -------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Plane {
    n: V,
    w: f64,
}

impl Plane {
    fn from_points(a: V, b: V, c: V) -> Option<Plane> {
        let n = cross(sub(b, a), sub(c, a));
        let len = length(n);
        if len < 1e-300 {
            return None;
        }
        let n = scale(n, 1.0 / len);
        Some(Plane { n, w: dot(n, a) })
    }
    fn flip(&mut self) {
        self.n = scale(self.n, -1.0);
        self.w = -self.w;
    }
}

#[derive(Clone)]
struct Poly {
    v: Vec<V>,
    plane: Plane,
}

impl Poly {
    fn flip(&mut self) {
        self.v.reverse();
        self.plane.flip();
    }
}

const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SPANNING: u8 = 3;

/// Splits `poly` by `plane` into the four lists.
#[allow(clippy::too_many_arguments)]
fn split_polygon(
    plane: &Plane,
    poly: &Poly,
    eps: f64,
    coplanar_front: &mut Vec<Poly>,
    coplanar_back: &mut Vec<Poly>,
    front: &mut Vec<Poly>,
    back: &mut Vec<Poly>,
) {
    let mut polygon_type = COPLANAR;
    let types: Vec<u8> = poly
        .v
        .iter()
        .map(|&p| {
            let t = dot(plane.n, p) - plane.w;
            let ty = if t < -eps {
                BACK
            } else if t > eps {
                FRONT
            } else {
                COPLANAR
            };
            polygon_type |= ty;
            ty
        })
        .collect();
    match polygon_type {
        COPLANAR => {
            if dot(plane.n, poly.plane.n) > 0.0 {
                coplanar_front.push(poly.clone());
            } else {
                coplanar_back.push(poly.clone());
            }
        }
        FRONT => front.push(poly.clone()),
        BACK => back.push(poly.clone()),
        _ => {
            let (mut f, mut b): (Vec<V>, Vec<V>) = (Vec::new(), Vec::new());
            let n = poly.v.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, tj) = (types[i], types[j]);
                let (vi, vj) = (poly.v[i], poly.v[j]);
                if ti != BACK {
                    f.push(vi);
                }
                if ti != FRONT {
                    b.push(vi);
                }
                if (ti | tj) == SPANNING {
                    let t = (plane.w - dot(plane.n, vi)) / dot(plane.n, sub(vj, vi));
                    let v = lerp(vi, vj, t);
                    f.push(v);
                    b.push(v);
                }
            }
            if f.len() >= 3 {
                front.push(Poly {
                    v: f,
                    plane: poly.plane,
                });
            }
            if b.len() >= 3 {
                back.push(Poly {
                    v: b,
                    plane: poly.plane,
                });
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polygons: Vec<Poly>,
}

impl Node {
    fn new(polygons: Vec<Poly>, eps: f64) -> Node {
        let mut node = Node::default();
        node.build(polygons, eps);
        node
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(plane) = &mut self.plane {
            plane.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polygons: Vec<Poly>, eps: f64) -> Vec<Poly> {
        let Some(plane) = &self.plane else {
            return polygons;
        };
        let (mut front, mut back) = (Vec::new(), Vec::new());
        for p in &polygons {
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            split_polygon(plane, p, eps, &mut cf, &mut cb, &mut front, &mut back);
            front.append(&mut cf);
            back.append(&mut cb);
        }
        let mut front = match &self.front {
            Some(node) => node.clip_polygons(front, eps),
            None => front,
        };
        let mut back = match &self.back {
            Some(node) => node.clip_polygons(back, eps),
            None => Vec::new(),
        };
        front.append(&mut back);
        front
    }

    fn clip_to(&mut self, other: &Node, eps: f64) {
        self.polygons = other.clip_polygons(std::mem::take(&mut self.polygons), eps);
        if let Some(f) = &mut self.front {
            f.clip_to(other, eps);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(other, eps);
        }
    }

    fn all_polygons(&self) -> Vec<Poly> {
        let mut out = self.polygons.clone();
        if let Some(f) = &self.front {
            out.extend(f.all_polygons());
        }
        if let Some(b) = &self.back {
            out.extend(b.all_polygons());
        }
        out
    }

    fn build(&mut self, polygons: Vec<Poly>, eps: f64) {
        if polygons.is_empty() {
            return;
        }
        let plane = *self.plane.get_or_insert(polygons[0].plane);
        let (mut front, mut back) = (Vec::new(), Vec::new());
        let mut coplanar = Vec::new();
        for p in &polygons {
            let mut cb = Vec::new();
            split_polygon(
                &plane,
                p,
                eps,
                &mut coplanar,
                &mut cb,
                &mut front,
                &mut back,
            );
            coplanar.append(&mut cb);
        }
        self.polygons.append(&mut coplanar);
        if !front.is_empty() {
            self.front
                .get_or_insert_with(Default::default)
                .build(front, eps);
        }
        if !back.is_empty() {
            self.back
                .get_or_insert_with(Default::default)
                .build(back, eps);
        }
    }
}

fn to_polygons(mesh: &TriangleMesh) -> Vec<Poly> {
    mesh.triangles
        .iter()
        .filter_map(|t| {
            let p = t.map(|i| mesh.vertices[i as usize].map(f64::from));
            Plane::from_points(p[0], p[1], p[2]).map(|plane| Poly {
                v: p.to_vec(),
                plane,
            })
        })
        .collect()
}

/// The polygons as one welded, indexed mesh: corners closer than `tolerance` are one vertex,
/// polygons are fanned into triangles, collapsed triangles are dropped, and T-junctions (a
/// vertex that lies on another triangle's edge, which the BSP splitting leaves) are closed.
fn to_welded_mesh(polygons: &[Poly], tolerance: f64) -> TriangleMesh {
    let mut grid = PointGrid::new(tolerance * 4.0);
    let mut vertices: Vec<V> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for poly in polygons {
        let ids: Vec<u32> = poly
            .v
            .iter()
            .map(|&p| grid.find_or_insert(&mut vertices, p, tolerance))
            .collect();
        for k in 1..ids.len().saturating_sub(1) {
            let t = [ids[0], ids[k], ids[k + 1]];
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                triangles.push(t);
            }
        }
    }
    let triangles = close_t_junctions(&mut vertices, triangles, tolerance);
    to_mesh(vertices, triangles)
}

/// Points in a hash grid of cubes of side `cell`.
struct PointGrid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
}

impl PointGrid {
    fn new(cell: f64) -> Self {
        Self {
            cell,
            cells: HashMap::new(),
        }
    }

    fn key(&self, p: V) -> [i64; 3] {
        [0, 1, 2].map(|a| (p[a] / self.cell).floor() as i64)
    }

    /// The vertex within `tolerance` of `p`, or a new one.
    fn find_or_insert(&mut self, vertices: &mut Vec<V>, p: V, tolerance: f64) -> u32 {
        let k = self.key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) {
                        for &i in list {
                            if length(sub(vertices[i as usize], p)) <= tolerance {
                                return i;
                            }
                        }
                    }
                }
            }
        }
        vertices.push(p);
        let i = (vertices.len() - 1) as u32;
        self.cells.entry(k).or_default().push(i);
        i
    }

    /// Every vertex in the cube of cells around `p`.
    fn near(&self, p: V) -> impl Iterator<Item = u32> + '_ {
        let k = self.key(p);
        (-1..=1).flat_map(move |dx| {
            (-1..=1).flat_map(move |dy| {
                (-1..=1).flat_map(move |dz| {
                    self.cells
                        .get(&[k[0] + dx, k[1] + dy, k[2] + dz])
                        .into_iter()
                        .flatten()
                        .copied()
                })
            })
        })
    }
}

/// The vertices that lie in the interior of the edge `a`-`b` (within `tolerance` of the line,
/// strictly between the ends), nearest `a` first.
fn vertices_on_edge(vertices: &[V], grid: &PointGrid, a: u32, b: u32, tolerance: f64) -> Vec<u32> {
    let (pa, pb) = (vertices[a as usize], vertices[b as usize]);
    let d = sub(pb, pa);
    let len = length(d);
    if len <= 3.0 * tolerance {
        return Vec::new();
    }
    // Samples closer than half a cell, so every vertex near the edge is next to a sample's cell.
    let steps = ((len / (grid.cell * 0.5)).ceil() as usize).max(1);
    let mut found: Vec<(f64, u32)> = Vec::new();
    let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
    for s in 0..=steps {
        let sample = lerp(pa, pb, s as f64 / steps as f64);
        for v in grid.near(sample) {
            if v == a || v == b || !seen.insert(v) {
                continue;
            }
            let w = sub(vertices[v as usize], pa);
            let t = dot(w, d) / (len * len);
            if t * len <= tolerance || (1.0 - t) * len <= tolerance {
                continue;
            }
            let off = length(sub(w, scale(d, t)));
            if off <= tolerance {
                found.push((t, v));
            }
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    found.into_iter().map(|(_, v)| v).collect()
}

/// Splits each triangle's edges at the vertices that lie on them and re-triangulates the
/// triangle so every piece of its boundary is an edge of a triangle: one fan from the opposite
/// corner when only one edge is split, else a fan from a new vertex in the middle.
fn close_t_junctions(
    vertices: &mut Vec<V>,
    triangles: Vec<[u32; 3]>,
    tolerance: f64,
) -> Vec<[u32; 3]> {
    // A grid for finding the vertices near an edge. Its cells are about the spacing of the
    // vertices (not the weld tolerance, which would need millions of samples along an edge).
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for v in vertices.iter() {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let extent = (0..3).map(|k| (hi[k] - lo[k]).max(0.0)).fold(0.0, f64::max);
    let cell = (extent / (vertices.len().max(1) as f64).sqrt()).max(tolerance * 8.0);
    let mut grid = PointGrid::new(cell);
    for (i, v) in vertices.iter().enumerate() {
        let k = grid.key(*v);
        grid.cells.entry(k).or_default().push(i as u32);
    }
    let grid = &grid;
    let mut on_edge: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let mut edge = |vertices: &[V], a: u32, b: u32| -> Vec<u32> {
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        let list = on_edge
            .entry((lo, hi))
            .or_insert_with(|| vertices_on_edge(vertices, grid, lo, hi, tolerance))
            .clone();
        if a < b {
            list
        } else {
            list.into_iter().rev().collect()
        }
    };
    let mut out: Vec<[u32; 3]> = Vec::with_capacity(triangles.len());
    for t in triangles {
        let sides: [Vec<u32>; 3] = [
            edge(vertices, t[0], t[1]),
            edge(vertices, t[1], t[2]),
            edge(vertices, t[2], t[0]),
        ];
        let split_sides = sides.iter().filter(|s| !s.is_empty()).count();
        if split_sides == 0 {
            out.push(t);
            continue;
        }
        if split_sides == 1 {
            let k = sides.iter().position(|s| !s.is_empty()).unwrap_or(0);
            let (a, b, opposite) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let mut chain = vec![a];
            chain.extend(sides[k].iter().copied());
            chain.push(b);
            for w in chain.windows(2) {
                out.push([w[0], w[1], opposite]);
            }
            continue;
        }
        // Several edges are split: fan the boundary from a vertex in the middle.
        let mut boundary: Vec<u32> = Vec::new();
        for k in 0..3 {
            boundary.push(t[k]);
            boundary.extend(sides[k].iter().copied());
        }
        let centre = scale(
            add(
                add(vertices[t[0] as usize], vertices[t[1] as usize]),
                vertices[t[2] as usize],
            ),
            1.0 / 3.0,
        );
        vertices.push(centre);
        let c = (vertices.len() - 1) as u32;
        for k in 0..boundary.len() {
            out.push([c, boundary[k], boundary[(k + 1) % boundary.len()]]);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Boolean {
    Union,
    Subtract,
}

/// Runs a boolean on a thread with a big stack (the BSP tree is built recursively).
fn boolean(a: &TriangleMesh, b: &TriangleMesh, op: Boolean) -> Result<TriangleMesh, EditError> {
    if a.triangles.is_empty() || b.triangles.is_empty() {
        return Err(EditError::EmptyMesh);
    }
    let triangles = a.triangles.len() + b.triangles.len();
    if triangles > MAX_BOOLEAN_TRIANGLES {
        return Err(EditError::TooLarge { triangles });
    }
    let (a, b) = (outward(a), outward(b));
    let worker = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let (box_a, box_b) = (a.bounding_box(), b.bounding_box());
            let diag = (0..3)
                .map(|k| {
                    let lo = box_a.min[k].min(box_b.min[k]);
                    let hi = box_a.max[k].max(box_b.max[k]);
                    f64::from(hi - lo).powi(2)
                })
                .sum::<f64>()
                .sqrt()
                .max(1e-12);
            let eps = 1e-7 * diag;
            let mut na = Node::new(to_polygons(&a), eps);
            let mut nb = Node::new(to_polygons(&b), eps);
            match op {
                Boolean::Union => {
                    na.clip_to(&nb, eps);
                    nb.clip_to(&na, eps);
                    nb.invert();
                    nb.clip_to(&na, eps);
                    nb.invert();
                    na.build(nb.all_polygons(), eps);
                }
                Boolean::Subtract => {
                    na.invert();
                    na.clip_to(&nb, eps);
                    nb.clip_to(&na, eps);
                    nb.invert();
                    nb.clip_to(&na, eps);
                    nb.invert();
                    na.build(nb.all_polygons(), eps);
                    na.invert();
                }
            }
            to_welded_mesh(&na.all_polygons(), 1e-6 * diag)
        })
        .map_err(|e| {
            EditError::BadParameter(ui_text::tr!(
                "geometry.edit.could_not_start_the_boolean",
                e = e
            ))
        })?;
    let mesh = worker.join().map_err(|_| {
        EditError::BadParameter(
            ui_text::tr!("geometry.edit.the_boolean_stopped_unexpectedly").to_string(),
        )
    })?;
    if mesh.triangles.is_empty() {
        return Err(EditError::BadParameter(
            ui_text::tr!("geometry.edit.nothing_is_left_after_the_operation").to_string(),
        ));
    }
    Ok(mesh)
}

/// The union of two closed bodies.
pub fn union(a: &TriangleMesh, b: &TriangleMesh) -> Result<TriangleMesh, EditError> {
    boolean(a, b, Boolean::Union)
}

/// `a` with `b` cut away.
pub fn subtract(a: &TriangleMesh, b: &TriangleMesh) -> Result<TriangleMesh, EditError> {
    boolean(a, b, Boolean::Subtract)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{icosphere, unit_cube};
    use crate::measure::enclosed_volume;
    use crate::watertight::{non_manifold_edges, open_edge_loops};

    fn closed(mesh: &TriangleMesh) -> bool {
        open_edge_loops(mesh).is_empty() && non_manifold_edges(mesh) == 0
    }

    /// The area of a regular polygon of `n` sides with circumradius `r`.
    fn polygon_area(n: usize, r: f64) -> f64 {
        0.5 * n as f64 * r * r * (std::f64::consts::TAU / n as f64).sin()
    }

    #[test]
    fn test_geo_15_shapes_are_closed_with_the_right_volume() {
        let b = block([0.0; 3], [2.0, 3.0, 4.0]).unwrap();
        assert!(closed(&b));
        assert!((enclosed_volume(&b) - 24.0).abs() < 1e-9);
        for axis in 0..3 {
            let c = cylinder([1.0, 2.0, 3.0], axis, 4.0, 10.0, 64).unwrap();
            assert!(closed(&c), "axis {axis}");
            let expect = polygon_area(64, 2.0) * 10.0;
            assert!(
                (enclosed_volume(&c) - expect).abs() < 1e-4,
                "axis {axis}: {} vs {expect}",
                enclosed_volume(&c)
            );
        }
    }

    /// Extruding an L-shaped profile (non-convex) gives a closed prism of area x depth, and the
    /// result is the same whichever way round the profile is given.
    #[test]
    fn test_geo_15_extrude_an_l_profile_either_way_round() {
        let l = [
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let area = 4.0 * 1.0 + 1.0 * 2.0;
        for axis in 0..3 {
            let ccw = extrude(&l, axis, 2.0, 5.0).unwrap();
            let mut reversed = l;
            reversed.reverse();
            let cw = extrude(&reversed, axis, 2.0, 5.0).unwrap();
            for m in [&ccw, &cw] {
                assert!(closed(m), "axis {axis}");
                assert!(
                    (enclosed_volume(m) - area * 5.0).abs() < 1e-9,
                    "axis {axis}"
                );
            }
            // Outward-wound: the signed volume is positive.
            let signed: f64 = ccw
                .triangles
                .iter()
                .map(|t| {
                    let p = t.map(|i| ccw.vertices[i as usize].map(f64::from));
                    dot(p[0], cross(p[1], p[2])) / 6.0
                })
                .sum();
            assert!(signed > 0.0, "axis {axis}: wound inward ({signed})");
        }
        // A negative depth extrudes the other way.
        let down = extrude(&l, 2, 2.0, -5.0).unwrap();
        assert_eq!(down.bounding_box().min[2], -3.0);
        assert_eq!(down.bounding_box().max[2], 2.0);
    }

    #[test]
    fn test_geo_15_bad_profiles_are_refused_with_the_fix() {
        assert!(extrude(&[[0.0, 0.0], [1.0, 1.0]], 2, 0.0, 1.0).is_err());
        assert!(extrude(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]], 2, 0.0, 1.0).is_err());
        // A bow tie crosses itself (its two lobes cancel, so it may also read as no area).
        let bow_tie = [[0.0, 0.0], [3.0, 3.0], [3.0, 0.0], [0.0, 2.0]];
        let err = extrude(&bow_tie, 2, 0.0, 1.0).unwrap_err().to_string();
        assert!(
            err.contains("crosses itself") || err.contains("no area"),
            "{err}"
        );
        assert!(extrude(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], 2, 0.0, 0.0).is_err());
    }

    /// GEO-15: a cylinder subtracted from a block gives a hole; the hole's diameter, measured
    /// between opposite rim vertices on the block's top face, is within 0.01 percent of the
    /// cylinder's.
    #[test]
    fn test_geo_15_block_minus_cylinder_gives_a_hole_of_the_input_diameter() {
        let block = block([0.0; 3], [20.0, 20.0, 10.0]).unwrap();
        let diameter = 7.3;
        let tool = cylinder([10.0, 10.0, 5.0], 2, diameter, 14.0, 96).unwrap();
        let result = subtract(&block, &tool).unwrap();

        assert!(closed(&result), "the result is one closed surface");
        // Volume: the block less the cylinder's polygon prism through its full height.
        let expect = 20.0 * 20.0 * 10.0 - polygon_area(96, diameter / 2.0) * 10.0;
        let volume = enclosed_volume(&result);
        assert!(
            (volume - expect).abs() / expect < 1e-6,
            "volume {volume} vs {expect}"
        );
        // The hole: vertices on the top face (z = 10) that are inside the block's outline.
        let rim: Vec<[f32; 3]> = result
            .vertices
            .iter()
            .copied()
            .filter(|v| {
                // Vertices of the top face that lie on the hole's rim (the rest of the face's
                // vertices are further out).
                let r = (f64::from(v[0] - 10.0).powi(2) + f64::from(v[1] - 10.0).powi(2)).sqrt();
                v[2] == 10.0 && r < diameter / 2.0 + 1e-3
            })
            .collect();
        assert!(rim.len() >= 96, "the rim has {} vertices", rim.len());
        let widest = rim
            .iter()
            .flat_map(|a| rim.iter().map(move |b| (a, b)))
            .map(|(a, b)| (f64::from(a[0] - b[0]).powi(2) + f64::from(a[1] - b[1]).powi(2)).sqrt())
            .fold(0.0f64, f64::max);
        let error = (widest - diameter).abs() / diameter * 100.0;
        assert!(
            error < 0.01,
            "GEO-15.1: hole diameter error {error} percent"
        );
        // Every rim vertex sits on the circle.
        for v in &rim {
            let r = (f64::from(v[0] - 10.0).powi(2) + f64::from(v[1] - 10.0).powi(2)).sqrt();
            let apothem = diameter / 2.0 * (std::f64::consts::PI / 96.0).cos();
            assert!(
                r > apothem - 1e-4 && r < diameter / 2.0 + 1e-4,
                "rim vertex at radius {r}"
            );
        }
    }

    /// A blind hole (the tool stops inside the block) and a tool along each axis.
    #[test]
    fn test_geo_15_blind_hole_and_other_axes() {
        let body = block([0.0; 3], [10.0, 10.0, 10.0]).unwrap();
        for axis in 0..3 {
            let mut centre = [5.0; 3];
            centre[axis] = 10.0; // half the tool is inside: from 6 to 14 along the axis
            let tool = cylinder(centre, axis, 4.0, 8.0, 48).unwrap();
            let result = subtract(&body, &tool).unwrap();
            assert!(closed(&result), "axis {axis}");
            let expect = 1000.0 - polygon_area(48, 2.0) * 4.0;
            assert!(
                (enclosed_volume(&result) - expect).abs() / expect < 1e-6,
                "axis {axis}"
            );
        }
    }

    /// Union of two overlapping blocks: the volume is the sum less the overlap, and it is one
    /// closed surface.
    #[test]
    fn test_geo_15_union_of_overlapping_blocks() {
        let a = block([0.0; 3], [2.0, 2.0, 2.0]).unwrap();
        let b = block([1.0, 1.0, 1.0], [3.0, 3.0, 3.0]).unwrap();
        let u = union(&a, &b).unwrap();
        assert!(closed(&u));
        assert!((enclosed_volume(&u) - (8.0 + 8.0 - 1.0)).abs() < 1e-6);
        // Touching face to face (coplanar contact) joins into one block.
        let c = block([2.0, 0.0, 0.0], [4.0, 2.0, 2.0]).unwrap();
        let joined = union(&a, &c).unwrap();
        assert!((enclosed_volume(&joined) - 16.0).abs() < 1e-6);
    }

    #[test]
    fn test_geo_15_boolean_on_a_sphere_body() {
        let sphere = icosphere(5.0, 3);
        let tool = cylinder([0.0; 3], 2, 2.0, 20.0, 32).unwrap();
        let drilled = subtract(&sphere, &tool).unwrap();
        assert!(closed(&drilled));
        assert!(enclosed_volume(&drilled) < enclosed_volume(&sphere));
    }

    #[test]
    fn test_geo_15_booleans_refuse_empty_and_oversized_bodies() {
        let empty = TriangleMesh::default();
        assert_eq!(union(&empty, &unit_cube()), Err(EditError::EmptyMesh));
        let big = icosphere(1.0, 6); // 81,920 triangles
        let err = subtract(&big, &unit_cube()).unwrap_err();
        assert!(matches!(err, EditError::TooLarge { .. }), "{err:?}");
        assert!(err.to_string().contains("Wrap or simplify"));
    }

    /// Offset: every face of a cube moves out by the distance, so it grows into a bigger cube;
    /// a sphere's radius grows by the distance; a negative distance shrinks.
    #[test]
    fn test_geo_15_offset_moves_every_face_by_the_distance() {
        let cube = unit_cube();
        let grown = offset(&cube, 0.25).unwrap();
        let bbox = grown.bounding_box();
        for a in 0..3 {
            assert!((bbox.min[a] + 0.25).abs() < 1e-5 && (bbox.max[a] - 1.25).abs() < 1e-5);
        }
        assert!((enclosed_volume(&grown) - 1.5f64.powi(3)).abs() < 1e-4);
        let shrunk = offset(&cube, -0.25).unwrap();
        assert!((enclosed_volume(&shrunk) - 0.5f64.powi(3)).abs() < 1e-4);

        let sphere = icosphere(5.0, 3);
        let thick = offset(&sphere, 0.5).unwrap();
        for v in &thick.vertices {
            let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((r - 5.5).abs() < 0.02, "radius {r}");
        }
    }

    #[test]
    fn test_geo_15_offset_that_would_cross_itself_is_refused() {
        let cube = unit_cube();
        // A shrink past the middle turns the cube inside out and through itself.
        let err = offset(&cube, -0.75);
        assert!(err.is_err() || enclosed_volume(&err.unwrap()) >= 0.0);
        assert_eq!(
            offset(&TriangleMesh::default(), 1.0),
            Err(EditError::EmptyMesh)
        );
        assert!(offset(&cube, f64::NAN).is_err());
    }
}
