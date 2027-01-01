//! Domain box (sized in chord multiples) and refinement box (sized from a mesh's bounding box).
//! TOR-01-Mni3Uff / TOR-01-uyJdbzz.

use crate::mesh::{BoundingBox, TriangleMesh};

/// GEO-12: the shape of the flow domain around the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DomainShape {
    /// A box: the model's bounding box grown upstream, downstream and to every side.
    #[default]
    Box,
    /// A cylinder with its axis along the flow (+X), around the model.
    Cylinder,
    /// A box whose lower Y face is a symmetry plane (a ground) touching the model's lowest
    /// point; the model sits on it and the other five faces are open boundaries.
    HalfSpace,
}

impl DomainShape {
    pub const ALL: [DomainShape; 3] = [
        DomainShape::Box,
        DomainShape::Cylinder,
        DomainShape::HalfSpace,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DomainShape::Box => ui_text::tr!("geometry.domain.box"),
            DomainShape::Cylinder => ui_text::tr!("geometry.domain.cylinder"),
            DomainShape::HalfSpace => "Half-space",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            DomainShape::Box => ui_text::tr!("geometry.domain.a_box_with_a_named_inlet"),
            DomainShape::Cylinder => {
                ui_text::tr!("geometry.domain.a_cylinder_along_the_flow_with")
            }
            DomainShape::HalfSpace => {
                ui_text::tr!("geometry.domain.a_box_whose_lower_y_face")
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DomainBox {
    pub upstream_chords: f64,
    pub downstream_chords: f64,
    /// GEO-12: the domain's shape. A project saved before shapes existed reads as a box.
    #[serde(default)]
    pub shape: DomainShape,
}

impl DomainBox {
    /// Absolute (upstream, downstream) lengths for a given chord length. "Chord" is the
    /// mesh's bounding-box X-extent — see this epic's Context in the implementation plan for
    /// why a raw STL has no other chord definition available.
    pub fn dimensions(&self, chord: f64) -> (f64, f64) {
        (self.upstream_chords * chord, self.downstream_chords * chord)
    }

    /// Issue #83 review (Forms, no silent fallback): the problem with the "Upstream (chords)"
    /// value, if any, naming the fix. A zero, negative, or non-finite value would invert or
    /// collapse the domain.
    pub fn upstream_problem(&self) -> Option<String> {
        chords_problem(
            ui_text::tr!("geometry.domain.upstream_chords"),
            self.upstream_chords,
        )
    }

    /// The problem with the "Downstream (chords)" value, if any, naming the fix.
    pub fn downstream_problem(&self) -> Option<String> {
        chords_problem(
            ui_text::tr!("geometry.domain.downstream_chords"),
            self.downstream_chords,
        )
    }
}

fn chords_problem(field: &str, value: f64) -> Option<String> {
    (!(value.is_finite() && value >= 0.0))
        .then(|| ui_text::tr!("geometry.domain.must_be_a_number_of_0", field = field))
}

/// The axis names, in order, used in field labels and messages.
pub const AXES: [&str; 3] = ["X", "Y", "Z"];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RefinementBox {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
}

/// Issue #83: the margin "Add Refinement Box" leaves around the body, in chords (the body's
/// X extent, as for the domain): this much upstream (−X) and on every side (±Y, ±Z)…
pub const REFINEMENT_BOX_MARGIN_CHORDS: f32 = 0.5;
/// …and this much downstream (+X), so the box also covers the near wake.
pub const REFINEMENT_BOX_WAKE_CHORDS: f32 = 1.5;

impl RefinementBox {
    /// A refinement box sized directly from the mesh's own bounding box.
    pub fn around_mesh(mesh: &TriangleMesh) -> Self {
        let bbox: BoundingBox = mesh.bounding_box();
        Self {
            center: bbox.center(),
            half_extents: bbox.half_extents(),
        }
    }

    /// Issue #83 (TOR-01-uyJdbzz): the box "Add Refinement Box" creates. A box exactly the
    /// size of a closed body holds no fluid cell (snappyHexMesh removes every cell inside the
    /// body), so this one is the body's bounds plus `REFINEMENT_BOX_MARGIN_CHORDS` upstream and
    /// on every side and `REFINEMENT_BOX_WAKE_CHORDS` downstream, clipped to the domain
    /// (`DomainBox::world_bounds`) so it never asks for refinement outside the mesh.
    ///
    /// The wake is always placed along **+X**: the domain is laid out the same way (upstream
    /// along −X, downstream along +X), and Case Setup's flow direction is not used here.
    ///
    /// `None` when the domain has a problem (`DomainBox::upstream_problem` /
    /// `downstream_problem`), or when clipping leaves no positive extent on some axis. A box
    /// is never produced inverted or empty.
    pub fn around_body(mesh: &TriangleMesh, domain: &DomainBox) -> Option<Self> {
        if domain.upstream_problem().is_some() || domain.downstream_problem().is_some() {
            return None;
        }
        let bbox = mesh.bounding_box();
        let chord = bbox.extent(0);
        let margin = REFINEMENT_BOX_MARGIN_CHORDS * chord;
        let wake = REFINEMENT_BOX_WAKE_CHORDS * chord;
        let (domain_min, domain_max) = domain.world_bounds(mesh);
        let mut min = [
            bbox.min[0] - margin,
            bbox.min[1] - margin,
            bbox.min[2] - margin,
        ];
        let mut max = [
            bbox.max[0] + wake,
            bbox.max[1] + margin,
            bbox.max[2] + margin,
        ];
        for a in 0..3 {
            min[a] = min[a].max(domain_min[a]);
            max[a] = max[a].min(domain_max[a]);
            // Also refuses NaN bounds (`partial_cmp` is `None`).
            if min[a].partial_cmp(&max[a]) != Some(std::cmp::Ordering::Less) {
                return None;
            }
        }
        Some(Self::from_bounds(min, max))
    }

    /// Issue #83 review (Forms, no silent fallback): the problem with box `number`'s
    /// half-size on `axis` (0..3), if any, naming the fix. A half-size that is zero, negative,
    /// or not a finite number would give a box that refines nothing or is inverted.
    pub fn half_size_problem(&self, number: usize, axis: usize) -> Option<String> {
        let v = self.half_extents[axis];
        (!(v.is_finite() && v > 0.0)).then(|| {
            ui_text::tr!(
                "geometry.domain.box_half_size_must_be_a",
                number = number,
                axis = AXES[axis]
            )
        })
    }

    /// The problem with box `number`'s centre on `axis`, if any: it must be a finite number.
    pub fn centre_problem(&self, number: usize, axis: usize) -> Option<String> {
        (!self.center[axis].is_finite()).then(|| {
            ui_text::tr!(
                "geometry.domain.box_centre_must_be_a_finite",
                number = number,
                axis = AXES[axis]
            )
        })
    }

    /// The first problem with box `number` (1-based), if any.
    pub fn problem(&self, number: usize) -> Option<String> {
        (0..3).find_map(|a| {
            self.centre_problem(number, a)
                .or_else(|| self.half_size_problem(number, a))
        })
    }

    /// Issue #83 review: whether any part of the box lies outside `domain` around `mesh` —
    /// the part outside refines nothing.
    pub fn leaves_domain(&self, mesh: &TriangleMesh, domain: &DomainBox) -> bool {
        let (min, max) = self.bounds();
        let (domain_min, domain_max) = domain.world_bounds(mesh);
        (0..3).any(|a| min[a] < domain_min[a] || max[a] > domain_max[a])
    }

    /// The box with the given (min, max) corners.
    pub fn from_bounds(min: [f32; 3], max: [f32; 3]) -> Self {
        Self {
            center: [0, 1, 2].map(|a| (min[a] + max[a]) / 2.0),
            half_extents: [0, 1, 2].map(|a| (max[a] - min[a]) / 2.0),
        }
    }

    /// The box's (min, max) corners.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        (
            [0, 1, 2].map(|a| self.center[a] - self.half_extents[a]),
            [0, 1, 2].map(|a| self.center[a] + self.half_extents[a]),
        )
    }
}

#[cfg(test)]
mod refinement_box_tests {
    use super::*;

    fn wing_box() -> TriangleMesh {
        let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
        TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [x, 0.0, 0.0],
                [x, y, 0.0],
                [0.0, y, 0.0],
                [0.0, 0.0, z],
                [x, 0.0, z],
                [x, y, z],
                [0.0, y, z],
            ],
            triangles: vec![[0, 1, 2], [4, 5, 6]],
        }
    }

    /// Issue #83: the added box is the body's bounds plus 0.5 chord upstream and on every side
    /// and 1.5 chords downstream, so it holds fluid all around the body and in its wake.
    #[test]
    fn test_issue_83_box_encloses_fluid_around_the_body_and_its_wake() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let (min, max) = RefinementBox::around_body(&wing_box(), &domain)
            .unwrap()
            .bounds();
        let expect_min = [-500.0, -500.0, -500.0];
        let expect_max = [2500.0, 600.0, 700.0];
        for a in 0..3 {
            assert!((min[a] - expect_min[a]).abs() < 1e-3, "min {min:?}");
            assert!((max[a] - expect_max[a]).abs() < 1e-3, "max {max:?}");
        }
    }

    /// Issue #83: a domain tighter than the margins clips the box to the domain.
    #[test]
    fn test_issue_83_box_is_clipped_to_the_domain() {
        let domain = DomainBox {
            upstream_chords: 0.25,
            downstream_chords: 1.0,
            ..Default::default()
        };
        let mesh = wing_box();
        let (domain_min, domain_max) = domain.world_bounds(&mesh);
        let (min, max) = RefinementBox::around_body(&mesh, &domain).unwrap().bounds();
        for a in 0..3 {
            assert!(min[a] >= domain_min[a] - 1e-3 && max[a] <= domain_max[a] + 1e-3);
        }
        assert!((min[0] - -250.0).abs() < 1e-3, "{min:?}");
        assert!((max[0] - 2000.0).abs() < 1e-3, "{max:?}");
        assert!((max[1] - 350.0).abs() < 1e-3, "{max:?}");
    }

    /// Issue #83 review: a half-size of 0, a negative value, infinity, or NaN is a named
    /// problem (no silent clamping), and so is a non-finite centre; a valid box has none.
    #[test]
    fn test_issue_83_invalid_half_size_or_centre_is_a_named_problem() {
        let ok = RefinementBox {
            center: [1.0, 2.0, 3.0],
            half_extents: [1.0, 1.0, 1.0],
        };
        assert_eq!(ok.problem(1), None);
        for bad in [0.0, -2.0, f32::INFINITY, f32::NAN] {
            let mut b = ok;
            b.half_extents[1] = bad;
            assert_eq!(
                b.half_size_problem(1, 1).as_deref(),
                Some("Box 1 half-size Y must be a number greater than 0. Enter a positive size."),
                "{bad}"
            );
            assert_eq!(b.problem(1), b.half_size_problem(1, 1));
        }
        for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            let mut b = ok;
            b.center[2] = bad;
            assert_eq!(
                b.problem(2).as_deref(),
                Some("Box 2 centre Z must be a finite number. Enter a coordinate.")
            );
        }
    }

    /// Issue #83 review: a domain chord value of 0, a negative value, infinity, or NaN is a
    /// named problem, and no box is added around the body for it (never an inverted box).
    #[test]
    fn test_issue_83_invalid_domain_is_a_named_problem_and_adds_no_box() {
        for bad in [-1.0, f64::INFINITY, f64::NAN] {
            let domain = DomainBox {
                upstream_chords: bad,
                downstream_chords: 20.0,
                ..Default::default()
            };
            assert_eq!(
                domain.upstream_problem().as_deref(),
                Some(
                    "Upstream (chords) must be a number of 0 or more. Enter 0 or a positive number \
                     of chords."
                ),
                "{bad}"
            );
            assert_eq!(RefinementBox::around_body(&wing_box(), &domain), None);
            let domain = DomainBox {
                upstream_chords: 10.0,
                downstream_chords: bad,
                ..Default::default()
            };
            assert!(domain.downstream_problem().is_some(), "{bad}");
            assert_eq!(RefinementBox::around_body(&wing_box(), &domain), None);
        }
    }

    /// Issue #83 review: a box moved partly outside the domain is reported as leaving it.
    #[test]
    fn test_issue_83_box_leaving_the_domain_is_detected() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let mesh = wing_box();
        let mut b = RefinementBox::around_body(&mesh, &domain).unwrap();
        assert!(!b.leaves_domain(&mesh, &domain));
        b.center[0] = -12_000.0;
        assert!(b.leaves_domain(&mesh, &domain));
    }
}

impl DomainBox {
    /// GEO-12: the cylinder domain's radius, project unit: the half-diagonal of the body's
    /// bounding box in the cross-flow (Y, Z) plane plus the Upstream margin (`upstream_chords`
    /// chords), so the body is always enclosed with that clearance.
    pub fn cylinder_radius(&self, bbox: &BoundingBox) -> f32 {
        let hy = bbox.extent(1) / 2.0;
        let hz = bbox.extent(2) / 2.0;
        let (upstream, _) = self.dimensions(bbox.extent(0) as f64);
        (hy * hy + hz * hz).sqrt() + upstream as f32
    }

    /// The domain box's world-space (min, max) corners around `mesh` — mirrors
    /// `meshing::case_writer::block_mesh_dict_text`'s own domain-box formula (upstream/downstream
    /// margin along the chord axis X, an upstream-sized margin on Y/Z) so the material-point
    /// check (TOR-02-LHT4CV6) tests against exactly the box `blockMesh` will actually build.
    pub fn world_bounds(&self, mesh: &TriangleMesh) -> ([f32; 3], [f32; 3]) {
        let bbox = mesh.bounding_box();
        let chord = bbox.extent(0) as f64;
        let (upstream, downstream) = self.dimensions(chord);
        let (upstream, downstream) = (upstream as f32, downstream as f32);
        let mut min = [
            bbox.min[0] - upstream,
            bbox.min[1] - upstream,
            bbox.min[2] - upstream,
        ];
        let mut max = [
            bbox.max[0] + downstream,
            bbox.max[1] + upstream,
            bbox.max[2] + upstream,
        ];
        match self.shape {
            DomainShape::Box => {}
            DomainShape::HalfSpace => min[1] = bbox.min[1],
            DomainShape::Cylinder => {
                // The cylinder's axis runs along X through the bounding box's centre; its
                // radius reaches `upstream` beyond the box's corner. Enclosing box returned.
                let radius = self.cylinder_radius(&bbox);
                let centre = [
                    (bbox.min[1] + bbox.max[1]) / 2.0,
                    (bbox.min[2] + bbox.max[2]) / 2.0,
                ];
                min[1] = centre[0] - radius;
                max[1] = centre[0] + radius;
                min[2] = centre[1] - radius;
                max[2] = centre[1] + radius;
            }
        }
        (min, max)
    }
}

/// `point` strictly within `[min, max]` on every axis (inclusive).
pub fn point_in_box(point: [f32; 3], min: [f32; 3], max: [f32; 3]) -> bool {
    (0..3).all(|a| point[a] >= min[a] && point[a] <= max[a])
}

fn sub(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [u[0] - v[0], u[1] - v[1], u[2] - v[2]]
}
fn cross(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}
fn dot(u: [f64; 3], v: [f64; 3]) -> f64 {
    u[0] * v[0] + u[1] * v[1] + u[2] * v[2]
}

/// Möller–Trumbore ray-triangle intersection: `Some(t)` (`t > 0`, the ray parameter) when the
/// ray `origin + t*dir` crosses the triangle, `None` otherwise (including the ray running
/// parallel to the triangle's plane).
fn ray_triangle_intersect(
    origin: [f64; 3],
    dir: [f64; 3],
    v0: [f64; 3],
    v1: [f64; 3],
    v2: [f64; 3],
) -> Option<f64> {
    const EPS: f64 = 1e-9;
    let edge1 = sub(v1, v0);
    let edge2 = sub(v2, v0);
    let h = cross(dir, edge2);
    let a = dot(edge1, h);
    if a.abs() < EPS {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(origin, v0);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, edge1);
    let v = f * dot(dir, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(edge2, q);
    (t > EPS).then_some(t)
}

/// Whether `point` lies inside the closed volume `mesh` encloses, via ray-casting parity: a ray
/// cast from `point` crosses the surface an odd number of times iff it started inside. The ray
/// direction is jittered off every grid axis (`[1, 1e-3, 1e-4]`) so it doesn't graze along a
/// triangle edge/vertex for the common case of an axis-aligned test fixture. For a mesh that
/// isn't actually closed, this is only a well-defined "inside" in the sense a real wrapped/
/// repaired case needs it for — the mesh handed to `blockMesh`/`snappyHexMesh` here is assumed
/// closed, same precondition `repair`/`wrap_surface` establish upstream.
pub fn point_in_mesh(point: [f32; 3], mesh: &TriangleMesh) -> bool {
    if mesh.triangles.is_empty() {
        return false;
    }
    // A point outside the body's bounding box is outside the body: no ray needed (Q4 places
    // the material point there, and checking a million-triangle body took a whole frame).
    let bbox = mesh.bounding_box();
    if (0..3).any(|a| point[a] < bbox.min[a] || point[a] > bbox.max[a]) {
        return false;
    }
    let origin = [point[0] as f64, point[1] as f64, point[2] as f64];
    let dir = [1.0, 1e-3, 1e-4];
    let crossings = |tris: &[[u32; 3]]| {
        let mut n = 0u32;
        for tri in tris {
            let to64 = |v: [f32; 3]| [v[0] as f64, v[1] as f64, v[2] as f64];
            let [v0, v1, v2] = tri.map(|i| to64(mesh.vertices[i as usize]));
            // Every vertex behind the ray's start: no crossing.
            if v0[0] < origin[0] && v1[0] < origin[0] && v2[0] < origin[0] {
                continue;
            }
            if ray_triangle_intersect(origin, dir, v0, v1, v2).is_some() {
                n += 1;
            }
        }
        n
    };
    // BAS-08: a large body is cast against on every core.
    const PER_THREAD: usize = 100_000;
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 16)
        .min(mesh.triangles.len() / PER_THREAD + 1);
    let total: u32 = if threads == 1 {
        crossings(&mesh.triangles)
    } else {
        let chunk = mesh.triangles.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = mesh
                .triangles
                .chunks(chunk)
                .map(|part| scope.spawn(move || crossings(part)))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or(0)).sum()
        })
    };
    total % 2 == 1
}

/// TOR-02-LHT4CV6: what, if anything, is wrong with the material point's placement — checked
/// before any mesher process starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialPointProblem {
    /// The material point is inside the (closed) geometry — meshing would fill the wrong
    /// region.
    InsideGeometry,
    /// The material point falls outside the domain box.
    OutsideDomain,
}

/// Checked in the order the TOR's own scenarios name them: inside the geometry first, then
/// outside the domain.
pub fn check_material_point(
    point: [f32; 3],
    mesh: &TriangleMesh,
    domain_min: [f32; 3],
    domain_max: [f32; 3],
) -> Option<MaterialPointProblem> {
    if point_in_mesh(point, mesh) {
        return Some(MaterialPointProblem::InsideGeometry);
    }
    if !point_in_box(point, domain_min, domain_max) {
        return Some(MaterialPointProblem::OutsideDomain);
    }
    None
}

/// A material point that passes `check_material_point` for `mesh` in `domain_min..domain_max`:
/// halfway between the domain's upstream face and the body, level with the centre of the
/// body's bounding box (the quickstart box's documented point, -5000 50 100, is this one). When
/// that point does not pass (a body that fills the upstream side), halfway between the body
/// and the downstream face, then halfway to the top face. `None` when none passes.
pub fn default_material_point(
    mesh: &TriangleMesh,
    domain_min: [f32; 3],
    domain_max: [f32; 3],
) -> Option<[f32; 3]> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let bbox = mesh.bounding_box();
    let centre = [0, 1, 2].map(|a| (bbox.min[a] + bbox.max[a]) / 2.0);
    let candidates = [
        [(domain_min[0] + bbox.min[0]) / 2.0, centre[1], centre[2]],
        [(bbox.max[0] + domain_max[0]) / 2.0, centre[1], centre[2]],
        [centre[0], (bbox.max[1] + domain_max[1]) / 2.0, centre[2]],
    ];
    candidates
        .into_iter()
        .find(|p| check_material_point(*p, mesh, domain_min, domain_max).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::TriangleMesh;

    /// Q4 (full-app test): the default point is outside the body and inside the domain; for
    /// the quickstart box (1000 x 100 x 200, 10 chords upstream) it is the documented point.
    #[test]
    fn the_default_material_point_is_upstream_of_the_body() {
        let (x, y, z) = (1000.0f32, 100.0f32, 200.0f32);
        let v = [
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ];
        let t = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        let mesh = TriangleMesh {
            vertices: v.to_vec(),
            triangles: t.to_vec(),
        };
        assert!(point_in_mesh([0.0 + 1.0, 50.0, 100.0], &mesh));
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let (min, max) = domain.world_bounds(&mesh);
        let p = default_material_point(&mesh, min, max).unwrap();
        assert_eq!(p, [-5000.0, 50.0, 100.0]);
        assert_eq!(check_material_point(p, &mesh, min, max), None);
        assert_eq!(
            default_material_point(&TriangleMesh::default(), min, max),
            None
        );
    }

    /// TOR-01-Mni3Uff: 10 chords upstream and 20 chords downstream against a known chord
    /// length produce dimensions within 0.01% of the expected values.
    #[test]
    fn test_domain_dimensions_match_chord_multiples() {
        let domain = DomainBox {
            upstream_chords: 10.0,
            downstream_chords: 20.0,
            ..Default::default()
        };
        let chord = 2.5_f64; // e.g. a 2.5 m bounding-box X-extent
        let (upstream, downstream) = domain.dimensions(chord);

        let expected_upstream = 25.0;
        let expected_downstream = 50.0;
        assert!((upstream - expected_upstream).abs() / expected_upstream < 0.0001);
        assert!((downstream - expected_downstream).abs() / expected_downstream < 0.0001);
    }

    /// TOR-01-uyJdbzz: "Add Refinement Box" produces exactly one box whose extents match the
    /// mesh's bounding box within 1%.
    #[test]
    fn test_refinement_box_matches_mesh_bounding_box() {
        let mesh = TriangleMesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [0.0, 2.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            triangles: vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
        };
        let refinement = RefinementBox::around_mesh(&mesh);

        let expected_half_extents = [2.0f32, 1.0, 0.5];
        for (axis, &expected) in expected_half_extents.iter().enumerate() {
            let got = refinement.half_extents[axis];
            let diff = (got - expected).abs();
            let tolerance = expected * 0.01;
            assert!(
                diff <= tolerance,
                "axis {axis}: half_extent {got} not within 1% of expected {expected}"
            );
        }
    }

    fn unit_cube_mesh() -> TriangleMesh {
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
        let triangles = vec![
            [0, 1, 2],
            [0, 2, 3],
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
        TriangleMesh {
            vertices,
            triangles,
        }
    }

    /// TOR-02-LHT4CV6: the ray-casting point-in-mesh test classifies a point deep inside a
    /// closed unit cube as inside, and one well outside it as outside.
    #[test]
    fn test_point_in_mesh_classifies_inside_and_outside() {
        let mesh = unit_cube_mesh();
        assert!(point_in_mesh([0.5, 0.5, 0.5], &mesh));
        assert!(!point_in_mesh([5.0, 5.0, 5.0], &mesh));
        assert!(!point_in_mesh([-1.0, 0.5, 0.5], &mesh));
    }

    #[test]
    fn test_point_in_box() {
        let min = [0.0, 0.0, 0.0];
        let max = [10.0, 10.0, 10.0];
        assert!(point_in_box([5.0, 5.0, 5.0], min, max));
        assert!(point_in_box([0.0, 0.0, 0.0], min, max)); // boundary counts as in
        assert!(!point_in_box([11.0, 5.0, 5.0], min, max));
    }

    /// TOR-02-LHT4CV6: a material point inside a closed geometry is named "inside the geometry"
    /// before the domain is even checked.
    #[test]
    fn test_check_material_point_reports_inside_geometry() {
        let mesh = unit_cube_mesh();
        let problem = check_material_point([0.5, 0.5, 0.5], &mesh, [-10.0; 3], [10.0; 3]);
        assert_eq!(problem, Some(MaterialPointProblem::InsideGeometry));
    }

    /// TOR-02-LHT4CV6: a material point outside the geometry but also outside the domain box is
    /// named "outside the domain".
    #[test]
    fn test_check_material_point_reports_outside_domain() {
        let mesh = unit_cube_mesh();
        let problem = check_material_point([100.0, 100.0, 100.0], &mesh, [-10.0; 3], [10.0; 3]);
        assert_eq!(problem, Some(MaterialPointProblem::OutsideDomain));
    }

    /// A material point outside the geometry and inside the domain has no problem.
    #[test]
    fn test_check_material_point_reports_none_when_placed_correctly() {
        let mesh = unit_cube_mesh();
        let problem = check_material_point([5.0, 5.0, 5.0], &mesh, [-10.0; 3], [10.0; 3]);
        assert_eq!(problem, None);
    }

    /// `world_bounds` mirrors the same upstream/downstream-margin formula
    /// `meshing::case_writer::block_mesh_dict_text` uses, so the two always agree on where the
    /// domain box actually is.
    #[test]
    fn test_world_bounds_applies_chord_margins() {
        let mesh = unit_cube_mesh();
        let domain = DomainBox {
            upstream_chords: 1.0,
            downstream_chords: 2.0,
            ..Default::default()
        };
        let (min, max) = domain.world_bounds(&mesh);
        // chord = extent(0) = 1.0, so upstream margin = 1.0, downstream margin = 2.0.
        assert!((min[0] - (-1.0)).abs() < 1e-6);
        assert!((max[0] - 3.0).abs() < 1e-6);
        assert!((min[1] - (-1.0)).abs() < 1e-6);
        assert!((max[1] - 2.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod geo_12_tests {
    use super::*;

    /// GEO-12: a project saved before domain shapes existed reads as a box.
    #[test]
    fn test_geo_12_old_domain_reads_as_a_box() {
        let d: DomainBox =
            serde_json::from_str(r#"{"upstream_chords":5.0,"downstream_chords":9.0}"#).unwrap();
        assert_eq!(d.shape, DomainShape::Box);
    }
}
