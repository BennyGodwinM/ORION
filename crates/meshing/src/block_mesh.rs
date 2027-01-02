//! MSH-02: structured multi-block meshes for `blockMesh`: any number of hex blocks, each with
//! its own cell counts and `simpleGrading`, curved (`arc`) edges, and named boundary patches,
//! written as a `blockMeshDict`. `o_grid_cylinder` builds the classic O-grid around a cylinder
//! (one block per sector of the ring between the cylinder and an outer circle).
//!
//! Lengths are in metres (`scale 1`). blockMesh's `simpleGrading` ratio is the last cell's
//! length over the first's along that block direction, which `o_grid_cylinder` uses radially.

/// One hex block: its 8 vertex indices in blockMesh order (`v0..v3` the bottom face
/// counter-clockwise seen from above, `v4..v7` above them), cells along its three directions
/// (`v0->v1`, `v1->v2`, `v0->v4`) and the expansion ratio along each.
#[derive(Clone, Debug, PartialEq)]
pub struct HexBlock {
    pub vertices: [usize; 8],
    pub cells: [u32; 3],
    pub grading: [f64; 3],
}

/// A curved block edge: a circular arc from vertex `start` to `end` through `through`.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcEdge {
    pub start: usize,
    pub end: usize,
    pub through: [f64; 3],
}

/// A boundary patch: its name, OpenFOAM patch type (`patch`, `wall`, `empty`, `symmetry`…) and
/// its block faces (4 vertex indices each).
#[derive(Clone, Debug, PartialEq)]
pub struct BlockPatch {
    pub name: String,
    pub patch_type: String,
    pub faces: Vec<[usize; 4]>,
}

/// A whole multi-block mesh description.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockMesh {
    pub vertices: Vec<[f64; 3]>,
    pub blocks: Vec<HexBlock>,
    pub arcs: Vec<ArcEdge>,
    /// Edges that follow a list of points (blockMesh `polyLine`), e.g. an airfoil surface.
    pub poly_lines: Vec<PolyLineEdge>,
    pub patches: Vec<BlockPatch>,
}

/// A block edge from vertex `start` to `end` through `points` in order (blockMesh
/// `polyLine`; the end vertices are not repeated in `points`).
#[derive(Clone, Debug, PartialEq)]
pub struct PolyLineEdge {
    pub start: usize,
    pub end: usize,
    pub points: Vec<[f64; 3]>,
}

/// A number written so OpenFOAM reads back the same `f64` (shortest round-trip form).
fn num(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v }; // no "-0"
    format!("{v:?}")
}

fn point(p: [f64; 3]) -> String {
    format!("({} {} {})", num(p[0]), num(p[1]), num(p[2]))
}

impl BlockMesh {
    /// The same mesh turned 90 degrees about the x axis, `(x, y, z)` to `(x, -z, y)`: a 2D mesh
    /// made in the x-y plane (empty direction z) then lies in the x-z plane (empty direction y),
    /// where ORION's angle of attack turns the inflow. A rotation, so every block keeps its
    /// handedness and blockMesh builds the same cells.
    #[must_use]
    pub fn turned_into_xz_plane(&self) -> BlockMesh {
        let turn = |p: [f64; 3]| [p[0], -p[2], p[1]];
        let mut mesh = self.clone();
        mesh.vertices = self.vertices.iter().copied().map(turn).collect();
        for arc in &mut mesh.arcs {
            arc.through = turn(arc.through);
        }
        for edge in &mut mesh.poly_lines {
            edge.points = edge.points.iter().copied().map(turn).collect();
        }
        mesh
    }

    /// Every problem that would make blockMesh refuse the description, each naming the fix.
    pub fn validate(&self) -> Result<(), String> {
        let n = self.vertices.len();
        if self.blocks.is_empty() {
            return Err(ui_text::tr!("meshing.block_mesh.the_mesh_has_no_blocks_add").into());
        }
        for (i, b) in self.blocks.iter().enumerate() {
            if let Some(v) = b.vertices.iter().find(|v| **v >= n) {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.block_names_vertex_but_there_are",
                    i = i,
                    v = v,
                    n = n
                ));
            }
            if b.cells.contains(&0) {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.block_has_0_cells_in_a",
                    i = i
                ));
            }
            if b.grading.iter().any(|g| !(g.is_finite() && *g > 0.0)) {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.block_has_an_expansion_ratio_that",
                    i = i
                ));
            }
        }
        for (i, a) in self.poly_lines.iter().enumerate() {
            if a.start >= n || a.end >= n {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.curve_names_a_vertex_that_does",
                    i = i,
                    n = n
                ));
            }
        }
        for (i, a) in self.arcs.iter().enumerate() {
            if a.start >= n || a.end >= n {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.arc_names_a_vertex_that_does",
                    i = i,
                    n = n
                ));
            }
        }
        for p in &self.patches {
            if !crate::case_writer::is_valid_openfoam_word(&p.name) {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.the_patch_name_is_not_a",
                    p = p.name
                ));
            }
            if p.faces.iter().flatten().any(|v| *v >= n) {
                return Err(ui_text::tr!(
                    "meshing.block_mesh.patch_names_a_vertex_that_does",
                    p = p.name,
                    n = n
                ));
            }
        }
        Ok(())
    }

    /// The `blockMeshDict` text (after `validate`).
    pub fn dict_text(&self) -> String {
        let mut s = String::from(
            "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       \
             dictionary;\n    object      blockMeshDict;\n}\n\nscale   1;\n\nvertices\n(\n",
        );
        for (i, v) in self.vertices.iter().enumerate() {
            s.push_str(&format!("    {}    // {i}\n", point(*v)));
        }
        s.push_str(");\n\nblocks\n(\n");
        for b in &self.blocks {
            let v = b.vertices.map(|v| v.to_string()).join(" ");
            let [nx, ny, nz] = b.cells;
            let g = b.grading.map(num).join(" ");
            s.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    hex ({v}) ({nx} {ny} {nz}) simpleGrading ({g})\n"
            ));
        }
        s.push_str(");\n\nedges\n(\n");
        for a in &self.arcs {
            s.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    arc {} {} {}\n",
                a.start,
                a.end,
                point(a.through)
            ));
        }
        for e in &self.poly_lines {
            let pts: Vec<String> = e.points.iter().map(|p| point(*p)).collect();
            s.push_str(&format!(
                // not-ui-text: OpenFOAM dictionary text
                "    polyLine {} {}\n    (\n        {}\n    )\n",
                e.start,
                e.end,
                pts.join("\n        ")
            ));
        }
        s.push_str(");\n\nboundary\n(\n");
        for p in &self.patches {
            s.push_str(&format!(
                "    {}\n    {{\n        type {};\n        faces\n        (\n",
                p.name, p.patch_type
            ));
            for f in &p.faces {
                s.push_str(&format!(
                    "            ({} {} {} {})\n",
                    f[0], f[1], f[2], f[3]
                ));
            }
            s.push_str("        );\n    }\n");
        }
        s.push_str(");\n\nmergePatchPairs\n(\n);\n");
        s
    }
}

/// MSH-02: an O-grid around a cylinder on the z axis, as inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct OGrid {
    /// Cylinder radius, m.
    pub radius: f64,
    /// Outer boundary radius, m (more than `radius`).
    pub outer_radius: f64,
    /// Span along z, m.
    pub span: f64,
    /// Blocks around the ring (3 or more).
    pub sectors: usize,
    /// Cells from the cylinder to the outer boundary.
    pub radial_cells: u32,
    /// Cells around each sector.
    pub cells_per_sector: u32,
    /// Cells along z; 1 makes a 2D mesh (`front`/`back` become `empty`).
    pub span_cells: u32,
    /// Outermost radial cell over the cell at the cylinder (simpleGrading's ratio).
    pub radial_grading: f64,
}

/// MSH-02: the O-grid's patch names.
pub const CYLINDER_PATCH: &str = "cylinder";
pub const OUTER_PATCH: &str = "farfield";
pub const FRONT_PATCH: &str = "front";
pub const BACK_PATCH: &str = "back";

/// MSH-02: the O-grid as a multi-block mesh: per sector `k` the vertices
/// `4k..4k+3` are (inner, outer) at z = 0 then at z = span; each block runs radially (x1),
/// counter-clockwise (x2) and along z (x3), and every circle segment is an `arc` through its
/// mid-angle point.
/// (MSH-01: the fully structured multi-block mesh type.)
pub fn o_grid_cylinder(g: &OGrid) -> Result<BlockMesh, String> {
    o_grid(g, false)
}

/// MSH-02: the symmetry plane patch of [`o_grid_half_cylinder`].
pub const SYMMETRY_PATCH: &str = "symmetry";

/// MSH-02: the upper half (y >= 0) of the O-grid, with a `symmetryPlane` patch on y = 0. The
/// `sectors` blocks share the half circle, so `sectors: 2` with `cells_per_sector: n` has the
/// same cell size as the full O-grid with `sectors: 4` and `n` cells per sector. The symmetry
/// plane holds the flow symmetric about y = 0, which rules out alternate vortex shedding; a
/// steady solver can then settle where the full circle would not.
pub fn o_grid_half_cylinder(g: &OGrid) -> Result<BlockMesh, String> {
    o_grid(g, true)
}

fn o_grid(g: &OGrid, half: bool) -> Result<BlockMesh, String> {
    if !(g.radius > 0.0 && g.radius.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_cylinder_radius_must_be_a").into());
    }
    if !(g.outer_radius > g.radius && g.outer_radius.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_outer_radius_must_be_larger").into());
    }
    if !(g.span > 0.0 && g.span.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_span_must_be_a_positive").into());
    }
    if half && g.sectors < 2 {
        return Err(ui_text::tr!("meshing.block_mesh.a_half_o_grid_needs_at_least").into());
    }
    if !half && g.sectors < 3 {
        return Err(ui_text::tr!("meshing.block_mesh.an_o_grid_needs_at_least").into());
    }
    let s = g.sectors;
    let turn = if half { 1.0 } else { 2.0 };
    let angle = |k: f64| turn * std::f64::consts::PI * k / s as f64;
    // The half grid has one more column of vertices (at 180 degrees); the full one wraps.
    let columns = if half { s + 1 } else { s };
    let at = |r: f64, a: f64, z: f64| [r * a.cos(), r * a.sin(), z];
    // Vertex index of (sector k, outer?, top?).
    let id = |k: usize, outer: bool, top: bool| {
        4 * (k % columns) + usize::from(outer) + 2 * usize::from(top)
    };
    let mut vertices = Vec::with_capacity(4 * columns);
    for k in 0..columns {
        let a = angle(k as f64);
        vertices.push(at(g.radius, a, 0.0));
        vertices.push(at(g.outer_radius, a, 0.0));
        vertices.push(at(g.radius, a, g.span));
        vertices.push(at(g.outer_radius, a, g.span));
    }
    let mut mesh = BlockMesh {
        vertices,
        ..Default::default()
    };
    let (mut cylinder, mut outer, mut front, mut back, mut symmetry) =
        (vec![], vec![], vec![], vec![], vec![]);
    for k in 0..s {
        let v = [
            id(k, false, false),
            id(k, true, false),
            id(k + 1, true, false),
            id(k + 1, false, false),
            id(k, false, true),
            id(k, true, true),
            id(k + 1, true, true),
            id(k + 1, false, true),
        ];
        mesh.blocks.push(HexBlock {
            vertices: v,
            cells: [g.radial_cells, g.cells_per_sector, g.span_cells],
            grading: [g.radial_grading, 1.0, 1.0],
        });
        let mid = angle(k as f64 + 0.5);
        for (outer_ring, r) in [(false, g.radius), (true, g.outer_radius)] {
            for (top, z) in [(false, 0.0), (true, g.span)] {
                mesh.arcs.push(ArcEdge {
                    start: id(k, outer_ring, top),
                    end: id(k + 1, outer_ring, top),
                    through: at(r, mid, z),
                });
            }
        }
        cylinder.push([v[0], v[4], v[7], v[3]]);
        outer.push([v[1], v[2], v[6], v[5]]);
        back.push([v[0], v[3], v[2], v[1]]);
        front.push([v[4], v[5], v[6], v[7]]);
        if half && k == 0 {
            symmetry.push([v[0], v[1], v[5], v[4]]);
        }
        if half && k + 1 == s {
            symmetry.push([v[3], v[7], v[6], v[2]]);
        }
    }
    let ends = if g.span_cells == 1 { "empty" } else { "patch" };
    mesh.patches = vec![
        BlockPatch {
            name: CYLINDER_PATCH.into(),
            patch_type: "wall".into(),
            faces: cylinder,
        },
        BlockPatch {
            name: OUTER_PATCH.into(),
            patch_type: "patch".into(),
            faces: outer,
        },
        BlockPatch {
            name: FRONT_PATCH.into(),
            patch_type: ends.into(),
            faces: front,
        },
        BlockPatch {
            name: BACK_PATCH.into(),
            patch_type: ends.into(),
            faces: back,
        },
    ];
    if half {
        mesh.patches.push(BlockPatch {
            name: SYMMETRY_PATCH.into(),
            patch_type: "symmetryPlane".into(),
            faces: symmetry,
        });
    }
    mesh.validate()?;
    Ok(mesh)
}

/// MSH-06: a 2D O-grid around a symmetric NACA 4-digit airfoil (`00tt`, closed trailing
/// edge), inputs. The chord lies on the x axis from the leading edge at the origin.
#[derive(Clone, Debug, PartialEq)]
pub struct AirfoilOGrid {
    /// Chord, m.
    pub chord: f64,
    /// Thickness over chord, e.g. 0.12 for NACA 0012 (0 to 0.4 exclusive).
    pub thickness: f64,
    /// Outer boundary radius about mid-chord, m (at least 2 chords).
    pub outer_radius: f64,
    /// Thickness along z, m (the one cell of the 2D mesh).
    pub span: f64,
    /// Cells from the airfoil to the outer boundary.
    pub radial_cells: u32,
    /// Cells along each quarter of the airfoil (4 blocks).
    pub cells_per_sector: u32,
    /// Outermost radial cell over the cell at the airfoil.
    pub radial_grading: f64,
    /// Use the open-trailing-edge NACA section (a short flat face at the trailing edge, as
    /// the 4-digit formula's -0.1015 coefficient gives) with a fifth block behind it. A sharp
    /// trailing edge leaves sliver cells there whose non-orthogonality (about 80 degrees)
    /// fails the mesh quality gate; the blunt one does not.
    pub blunt_trailing_edge: bool,
}

/// MSH-06: the airfoil O-grid's wall patch name (the others are `farfield`, `front`, `back`).
pub const AIRFOIL_PATCH: &str = "airfoil";

/// Half-thickness of a NACA 4-digit symmetric section at `x` (0..=1, chord 1) with the
/// closed-trailing-edge coefficient.
pub fn naca_half_thickness(t: f64, x: f64) -> f64 {
    naca_half_thickness_with(t, x, 0.1036)
}

/// Like `naca_half_thickness`, with the original open-trailing-edge coefficient (the section
/// is 0.252 % of chord thick at x = 1 for t = 0.12).
pub fn naca_half_thickness_open(t: f64, x: f64) -> f64 {
    naca_half_thickness_with(t, x, 0.1015)
}

fn naca_half_thickness_with(t: f64, x: f64, last: f64) -> f64 {
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - last * x.powi(4))
}

/// MSH-06: a 2D O-grid (one cell thick, `front`/`back` empty) around a symmetric NACA
/// airfoil: 4 blocks whose inner edges follow the airfoil as `polyLine` curves (trailing
/// edge, upper mid-chord, leading edge, lower mid-chord) and whose outer edges are arcs of a
/// circle about mid-chord.
pub fn o_grid_airfoil(a: &AirfoilOGrid) -> Result<BlockMesh, String> {
    if !(a.chord > 0.0 && a.chord.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_chord_must_be_a_positive").into());
    }
    if !(a.thickness > 0.0 && a.thickness < 0.4) {
        return Err(ui_text::tr!("meshing.block_mesh.the_thickness_must_be_between_0").into());
    }
    if !(a.outer_radius >= 2.0 * a.chord && a.outer_radius.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_outer_radius_must_be_at").into());
    }
    if !(a.span > 0.0 && a.span.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_span_must_be_a_positive").into());
    }
    let c = a.chord;
    let blunt = a.blunt_trailing_edge;
    let y = |x: f64| {
        c * if blunt {
            naca_half_thickness_open(a.thickness, x / c)
        } else {
            naca_half_thickness(a.thickness, x / c)
        }
    };
    let centre = 0.5 * c;
    // Inner (airfoil) corners and the angles (in quarter turns about mid-chord) of their outer
    // partners: trailing edge, upper mid-chord, leading edge, lower mid-chord. A blunt
    // trailing edge has an upper and a lower corner, whose grid lines leave at 45 degrees
    // up and down (bisecting the flow's angle there) and a fifth block behind the flat face.
    let (inner, angles): (Vec<[f64; 2]>, Vec<f64>) = if blunt {
        (
            vec![
                [c, y(c)],
                [centre, y(centre)],
                [0.0, 0.0],
                [centre, -y(centre)],
                [c, -y(c)],
            ],
            vec![0.5, 1.0, 2.0, 3.0, 3.5],
        )
    } else {
        (
            vec![
                [c, 0.0],
                [centre, y(centre)],
                [0.0, 0.0],
                [centre, -y(centre)],
            ],
            vec![0.0, 1.0, 2.0, 3.0],
        )
    };
    let n = inner.len();
    let ring = |k: f64| {
        let t = std::f64::consts::FRAC_PI_2 * k;
        [centre + a.outer_radius * t.cos(), a.outer_radius * t.sin()]
    };
    let id =
        |k: usize, outer: bool, top: bool| 4 * (k % n) + usize::from(outer) + 2 * usize::from(top);
    let mut mesh = BlockMesh::default();
    for (k, p) in inner.iter().enumerate() {
        let q = ring(angles[k]);
        // (inner, outer) at z = 0, then at z = span, matching `id`.
        mesh.vertices.push([p[0], p[1], 0.0]);
        mesh.vertices.push([q[0], q[1], 0.0]);
        mesh.vertices.push([p[0], p[1], a.span]);
        mesh.vertices.push([q[0], q[1], a.span]);
    }
    // Airfoil points strictly between the block corners, with cosine spacing in x so the
    // curve is resolved near the leading edge. Upper surface runs from x = c to 0, lower from
    // 0 to c, both counter-clockwise about mid-chord.
    let samples = 40;
    let span_points = |from: f64, to: f64, upper: bool, z: f64| -> Vec<[f64; 3]> {
        (1..samples)
            .map(|i| {
                let f = f64::from(i) / f64::from(samples);
                // Map along x with cosine clustering towards the leading edge (x = 0).
                let (lo, hi) = (from.min(to), from.max(to));
                let u = if from > to { 1.0 - f } else { f };
                let x = if lo == 0.0 {
                    hi * (1.0 - (u * std::f64::consts::FRAC_PI_2).cos())
                } else {
                    lo + (hi - lo) * u
                };
                let yy = if upper { y(x) } else { -y(x) };
                [x, yy, z]
            })
            .collect()
    };
    let (mut wall, mut outer, mut front, mut back) = (vec![], vec![], vec![], vec![]);
    for k in 0..n {
        let v = [
            id(k, false, false),
            id(k, true, false),
            id(k + 1, true, false),
            id(k + 1, false, false),
            id(k, false, true),
            id(k, true, true),
            id(k + 1, true, true),
            id(k + 1, false, true),
        ];
        // The block behind a blunt trailing edge spans its quarter turn with half a
        // sector's cells; its inner edge is the flat face (a straight edge).
        let trailing = blunt && k == n - 1;
        let along = if trailing {
            (a.cells_per_sector / 2).max(4)
        } else {
            a.cells_per_sector
        };
        mesh.blocks.push(HexBlock {
            vertices: v,
            cells: [a.radial_cells, along, 1],
            grading: [a.radial_grading, 1.0, 1.0],
        });
        let (from, to) = (inner[k][0], inner[(k + 1) % n][0]);
        let upper = k < 2;
        let next_angle = if k + 1 == n {
            angles[0] + 4.0
        } else {
            angles[k + 1]
        };
        for (top, z) in [(false, 0.0), (true, a.span)] {
            if !trailing {
                mesh.poly_lines.push(PolyLineEdge {
                    start: id(k, false, top),
                    end: id(k + 1, false, top),
                    points: span_points(from, to, upper, z),
                });
            }
            let mid = ring(0.5 * (angles[k] + next_angle));
            mesh.arcs.push(ArcEdge {
                start: id(k, true, top),
                end: id(k + 1, true, top),
                through: [mid[0], mid[1], z],
            });
        }
        wall.push([v[0], v[4], v[7], v[3]]);
        outer.push([v[1], v[2], v[6], v[5]]);
        back.push([v[0], v[3], v[2], v[1]]);
        front.push([v[4], v[5], v[6], v[7]]);
    }
    let patch = |name: &str, patch_type: &str, faces| BlockPatch {
        name: name.into(),
        patch_type: patch_type.into(),
        faces,
    };
    mesh.patches = vec![
        patch(AIRFOIL_PATCH, "wall", wall),
        patch(OUTER_PATCH, "patch", outer),
        patch(FRONT_PATCH, "empty", front),
        patch(BACK_PATCH, "empty", back),
    ];
    mesh.validate()?;
    Ok(mesh)
}

/// MSH-07: an axisymmetric pipe as one wedge block, inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct WedgePipe {
    /// Pipe radius, m.
    pub radius: f64,
    /// Pipe length along x, m.
    pub length: f64,
    /// Whole wedge angle, degrees (more than 0, less than 5).
    pub angle_deg: f64,
    /// Cells from the axis to the wall.
    pub radial_cells: u32,
    /// Cells along the pipe.
    pub axial_cells: u32,
    /// Cell at the wall over the cell at the axis (simpleGrading's ratio; below 1 makes the
    /// cells finer at the wall).
    pub radial_grading: f64,
}

/// MSH-07: the wedge pipe's patch names.
pub const WEDGE_FRONT_PATCH: &str = "front";
pub const WEDGE_BACK_PATCH: &str = "back";
pub const PIPE_WALL_PATCH: &str = "wall";
pub const PIPE_INLET_PATCH: &str = "inlet";
pub const PIPE_OUTLET_PATCH: &str = "outlet";
pub const PIPE_AXIS_PATCH: &str = "axis";

/// MSH-07: an axisymmetric (wedge) mesh of a pipe along the x axis: one block, one cell
/// thick across the wedge, symmetric about the x-y plane, its axis edge collapsed (blockMesh
/// leaves no faces there). `front` and `back` are `wedge` patches; the wall edges are arcs.
pub fn wedge_pipe(w: &WedgePipe) -> Result<BlockMesh, String> {
    if !(w.radius > 0.0 && w.radius.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_pipe_radius_must_be_a").into());
    }
    if !(w.length > 0.0 && w.length.is_finite()) {
        return Err(ui_text::tr!("meshing.block_mesh.the_pipe_length_must_be_a").into());
    }
    if !(w.angle_deg > 0.0 && w.angle_deg < 5.0) {
        return Err(ui_text::tr!("meshing.block_mesh.the_wedge_angle_must_be_more").into());
    }
    let half = (w.angle_deg / 2.0).to_radians();
    let (c, s) = (w.radius * half.cos(), w.radius * half.sin());
    let (l, r) = (w.length, w.radius);
    // 0, 3: axis at x = 0 and x = L; 1, 2: wall on the back (z < 0) side; 4, 5: front side.
    // The block runs radially (x1, on the front side), along x (x2) and towards the back
    // (x3), which keeps it right-handed.
    let mut mesh = BlockMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [0.0, c, -s],
            [l, c, -s],
            [l, 0.0, 0.0],
            [0.0, c, s],
            [l, c, s],
        ],
        blocks: vec![HexBlock {
            vertices: [0, 4, 5, 3, 0, 1, 2, 3],
            cells: [w.radial_cells, w.axial_cells, 1],
            grading: [w.radial_grading, 1.0, 1.0],
        }],
        arcs: vec![
            ArcEdge {
                start: 1,
                end: 4,
                through: [0.0, r, 0.0],
            },
            ArcEdge {
                start: 2,
                end: 5,
                through: [l, r, 0.0],
            },
        ],
        poly_lines: Vec::new(),
        patches: Vec::new(),
    };
    let patch = |name: &str, patch_type: &str, faces: Vec<[usize; 4]>| BlockPatch {
        name: name.into(),
        patch_type: patch_type.into(),
        faces,
    };
    mesh.patches = vec![
        patch(WEDGE_FRONT_PATCH, "wedge", vec![[0, 4, 5, 3]]),
        patch(WEDGE_BACK_PATCH, "wedge", vec![[0, 3, 2, 1]]),
        patch(PIPE_WALL_PATCH, "wall", vec![[1, 2, 5, 4]]),
        patch(PIPE_INLET_PATCH, "patch", vec![[0, 1, 4, 0]]),
        patch(PIPE_OUTLET_PATCH, "patch", vec![[3, 5, 2, 3]]),
        // The collapsed axis face has no area; naming it keeps blockMesh from warning about
        // an undefined face. It holds no faces in the mesh.
        patch(PIPE_AXIS_PATCH, "empty", vec![[0, 3, 3, 0]]),
    ];
    mesh.validate()?;
    Ok(mesh)
}

/// MSH-02: the radial points of a mesh along the line at angle 0 and z = 0, nearest the
/// cylinder first — for checking the written mesh's expansion ratio.
pub fn radial_line(points: &[[f64; 3]], tolerance: f64) -> Vec<f64> {
    let mut r: Vec<f64> = points
        .iter()
        .filter(|p| p[1].abs() < tolerance && p[2].abs() < tolerance && p[0] > 0.0)
        .map(|p| p[0])
        .collect();
    r.sort_by(f64::total_cmp);
    r.dedup_by(|a, b| (*a - *b).abs() < tolerance);
    r
}

/// MSH-02: blockMesh's cell lengths along one graded direction: `n` cells over `length` whose
/// last cell is `ratio` times the first (a geometric series).
pub fn graded_lengths(length: f64, n: u32, ratio: f64) -> Vec<f64> {
    if n == 1 {
        return vec![length];
    }
    let q = ratio.powf(1.0 / f64::from(n - 1));
    let first = if (q - 1.0).abs() < 1e-15 {
        length / f64::from(n)
    } else {
        length * (1.0 - q) / (1.0 - q.powi(n as i32))
    };
    (0..n).map(|i| first * q.powi(i as i32)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_sector() -> OGrid {
        OGrid {
            radius: 0.5,
            outer_radius: 5.0,
            span: 0.1,
            sectors: 3,
            radial_cells: 20,
            cells_per_sector: 16,
            span_cells: 1,
            radial_grading: 12.0,
        }
    }

    #[test]
    fn test_msh_02_half_o_grid_closes_on_a_symmetry_plane_at_y_0() {
        let g = OGrid {
            sectors: 2,
            ..three_sector()
        };
        let m = o_grid_half_cylinder(&g).unwrap();
        assert_eq!(m.blocks.len(), 2);
        // Three columns of vertices: 0, 90 and 180 degrees.
        assert_eq!(m.vertices.len(), 12);
        assert!(m.vertices.iter().all(|v| v[1] >= -1e-12));
        let sym = m.patches.iter().find(|p| p.name == SYMMETRY_PATCH).unwrap();
        assert_eq!(sym.patch_type, "symmetryPlane");
        assert_eq!(sym.faces.len(), 2);
        // Every symmetry face lies on y = 0.
        for f in &sym.faces {
            assert!(f.iter().all(|&i| m.vertices[i][1].abs() < 1e-12));
        }
        // One block is too few; the full grid keeps its own limit of three.
        assert!(o_grid_half_cylinder(&OGrid {
            sectors: 1,
            ..g.clone()
        })
        .is_err());
        assert!(o_grid_cylinder(&g).is_err());
    }

    #[test]
    fn test_msh_02_o_grid_has_one_graded_block_per_sector_and_arcs() {
        let mesh = o_grid_cylinder(&three_sector()).unwrap();
        assert_eq!(mesh.blocks.len(), 3);
        assert_eq!(mesh.vertices.len(), 12);
        assert_eq!(mesh.arcs.len(), 12);
        for a in &mesh.arcs {
            // Each arc's points lie on one circle at one z.
            let (s, e) = (mesh.vertices[a.start], mesh.vertices[a.end]);
            let r = |p: [f64; 3]| p[0].hypot(p[1]);
            assert!((r(s) - r(a.through)).abs() < 1e-12 && (r(e) - r(s)).abs() < 1e-12);
            assert_eq!(s[2], a.through[2]);
        }
        let text = mesh.dict_text();
        assert!(
            text.contains("hex (0 1 5 4 2 3 7 6) (20 16 1) simpleGrading (12.0 1.0 1.0)"),
            "{text}"
        );
        assert!(
            text.contains("hex (8 9 1 0 10 11 3 2) (20 16 1) simpleGrading (12.0 1.0 1.0)"),
            "{text}"
        );
        assert!(text.contains("arc 0 4 ("), "{text}");
        assert!(text.contains("    cylinder\n    {\n        type wall;"));
        assert!(text.contains("    front\n    {\n        type empty;"));
    }

    #[test]
    fn test_msh_02_bad_inputs_name_the_fix() {
        let mut g = three_sector();
        g.sectors = 2;
        assert!(o_grid_cylinder(&g)
            .unwrap_err()
            .contains("at least 3 blocks"));
        let mut g = three_sector();
        g.outer_radius = 0.4;
        assert!(o_grid_cylinder(&g)
            .unwrap_err()
            .contains("larger than the cylinder radius"));
        let mut g = three_sector();
        g.radial_cells = 0;
        assert!(o_grid_cylinder(&g).unwrap_err().contains("at least 1 cell"));
        let mut g = three_sector();
        g.radial_grading = -1.0;
        assert!(o_grid_cylinder(&g).unwrap_err().contains("expansion ratio"));
    }

    #[test]
    fn test_msh_02_graded_lengths_sum_and_ratio() {
        let l = graded_lengths(4.5, 20, 12.0);
        assert!((l.iter().sum::<f64>() - 4.5).abs() < 1e-12);
        assert!((l[19] / l[0] - 12.0).abs() < 1e-12);
        assert_eq!(graded_lengths(2.0, 4, 1.0), vec![0.5; 4]);
        let pts = [
            [1.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        assert_eq!(radial_line(&pts, 1e-9), vec![0.5, 1.0, 2.0]);
    }

    #[test]
    fn test_msh_07_wedge_pipe_is_one_block_with_two_wedge_patches() {
        let w = WedgePipe {
            radius: 0.5,
            length: 10.0,
            angle_deg: 2.0,
            radial_cells: 20,
            axial_cells: 100,
            radial_grading: 1.0,
        };
        let mesh = wedge_pipe(&w).unwrap();
        assert_eq!(mesh.blocks.len(), 1);
        assert_eq!(mesh.blocks[0].cells, [20, 100, 1]);
        let wedges: Vec<&str> = mesh
            .patches
            .iter()
            .filter(|p| p.patch_type == "wedge")
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(wedges, [WEDGE_FRONT_PATCH, WEDGE_BACK_PATCH]);
        // The wall points sit at plus and minus half the angle about the x-y plane.
        let [_, y, z] = mesh.vertices[4];
        assert!((z.atan2(y).to_degrees() - 1.0).abs() < 1e-12);
        let text = mesh.dict_text();
        assert!(text.contains("hex (0 4 5 3 0 1 2 3) (20 100 1)"), "{text}");
        for bad in [0.0, 5.0, -1.0] {
            let err = wedge_pipe(&WedgePipe {
                angle_deg: bad,
                ..w.clone()
            })
            .unwrap_err();
            assert!(err.contains("less than 5 degrees"), "{err}");
        }
    }

    /// The blunt trailing edge (the airfoil example's mesh): five blocks, the fifth behind the
    /// flat face, which is part of the wall; the section is open (0.252 % thick at x = 1).
    #[test]
    fn test_msh_06_blunt_trailing_edge_adds_a_block_behind_the_flat_face() {
        let a = AirfoilOGrid {
            chord: 1.0,
            thickness: 0.12,
            outer_radius: 20.0,
            span: 0.1,
            radial_cells: 10,
            cells_per_sector: 8,
            radial_grading: 50.0,
            blunt_trailing_edge: true,
        };
        let mesh = o_grid_airfoil(&a).unwrap();
        assert_eq!(mesh.blocks.len(), 5);
        assert_eq!(mesh.blocks[4].cells, [10, 4, 1]);
        assert_eq!(mesh.poly_lines.len(), 8, "the flat face is a straight edge");
        assert!((2.0 * naca_half_thickness_open(0.12, 1.0) - 0.00252).abs() < 1e-5);
        assert_eq!(
            mesh.vertices[0],
            [1.0, naca_half_thickness_open(0.12, 1.0), 0.0]
        );
        let wall = mesh
            .patches
            .iter()
            .find(|p| p.name == AIRFOIL_PATCH)
            .unwrap();
        assert_eq!(wall.faces.len(), 5);
    }

    #[test]
    fn test_msh_06_airfoil_o_grid_follows_the_naca_surface_in_one_layer() {
        let a = AirfoilOGrid {
            chord: 2.0,
            thickness: 0.12,
            outer_radius: 40.0,
            span: 0.1,
            radial_cells: 10,
            cells_per_sector: 8,
            radial_grading: 50.0,
            blunt_trailing_edge: false,
        };
        let mesh = o_grid_airfoil(&a).unwrap();
        assert_eq!(mesh.blocks.len(), 4);
        assert!(mesh.blocks.iter().all(|b| b.cells[2] == 1));
        assert_eq!(mesh.poly_lines.len(), 8);
        // NACA 0012 is 12 percent thick at 30 percent chord.
        assert!((2.0 * naca_half_thickness(0.12, 0.3) - 0.12).abs() < 2e-4);
        assert!(
            naca_half_thickness(0.12, 1.0).abs() < 1e-12,
            "closed trailing edge"
        );
        for e in &mesh.poly_lines {
            for p in &e.points {
                let half = a.chord * naca_half_thickness(a.thickness, p[0] / a.chord);
                assert!((p[1].abs() - half).abs() < 1e-12, "{p:?}");
                assert!(p[0] > 0.0 && p[0] < a.chord);
            }
        }
        let empties: Vec<&str> = mesh
            .patches
            .iter()
            .filter(|p| p.patch_type == "empty")
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(empties, [FRONT_PATCH, BACK_PATCH]);
        assert!(mesh.dict_text().contains("polyLine 0 4"));
        let err = o_grid_airfoil(&AirfoilOGrid {
            outer_radius: 3.0,
            ..a.clone()
        })
        .unwrap_err();
        assert!(err.contains("at least 2 chords"), "{err}");
    }
}
