//! UIX-36: picking in the 3D view, in six modes — point, edge, face, cell, part and box
//! region. A `PickScene` holds what the view draws (the surface triangles, the parts they belong
//! to, and the mesh's cells once there is a mesh); a click becomes a world-space ray through
//! the renderer's own camera (`OrbitCamera::screen_to_ray`), and a dragged rectangle selects
//! everything whose centre the camera shows inside it. Every pick returns a `Selection` that
//! carries its own highlight geometry, so the view can draw it on the very frame of the click.

use crate::viewport::OrbitCamera;
use geometry::mesh::TriangleMesh;
use meshing::poly_topology::PolyTopology;
use std::collections::HashMap;
use std::sync::Arc;

/// The six pick modes (UIX-36).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickMode {
    Point,
    Edge,
    Face,
    Cell,
    Part,
    BoxRegion,
}

impl PickMode {
    pub const ALL: [PickMode; 6] = [
        PickMode::Point,
        PickMode::Edge,
        PickMode::Face,
        PickMode::Cell,
        PickMode::Part,
        PickMode::BoxRegion,
    ];

    /// The mode's name on its toolbar button.
    pub fn label(self) -> &'static str {
        match self {
            PickMode::Point => ui_text::tr!("picking.point"),
            PickMode::Edge => ui_text::tr!("picking.edge"),
            PickMode::Face => ui_text::tr!("picking.face"),
            PickMode::Cell => ui_text::tr!("picking.cell"),
            PickMode::Part => ui_text::tr!("picking.part"),
            PickMode::BoxRegion => ui_text::tr!("picking.box_region"),
        }
    }

    /// What the user does next, shown under the view while the mode is on.
    pub fn hint(self) -> &'static str {
        match self {
            PickMode::Point => ui_text::tr!("picking.click_the_surface_to_pick_a"),
            PickMode::Edge => ui_text::tr!("picking.click_near_an_edge_to_pick"),
            PickMode::Face => ui_text::tr!("picking.click_a_face_to_pick_it"),
            PickMode::Cell => ui_text::tr!("picking.click_the_mesh_to_pick_the"),
            PickMode::Part => ui_text::tr!("picking.click_a_part_to_pick_all"),
            PickMode::BoxRegion => {
                ui_text::tr!("picking.drag_a_rectangle_to_pick_everything")
            }
        }
    }
}

/// What a pick selected.
#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    /// A point on the surface.
    Point([f64; 3]),
    /// An edge between two surface vertices (a feature edge where the click's face has one).
    Edge { a: [f64; 3], b: [f64; 3] },
    /// One surface triangle (an index into the scene's mesh).
    Face(u32),
    /// One mesh cell.
    Cell(usize),
    /// One part: its index in `PickScene::parts`.
    Part(usize),
    /// Everything inside a dragged rectangle: the surface triangles and mesh cells whose centres
    /// show inside it, and the world-space box around them.
    Region {
        triangles: Vec<u32>,
        cells: Vec<usize>,
        min: [f64; 3],
        max: [f64; 3],
    },
}

/// A pick plus the geometry that highlights it.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub mode: PickMode,
    pub picked: Picked,
    /// Triangles to fill (faces, cells, parts, regions).
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// Segments to draw (edges).
    pub lines: Vec<[[f32; 3]; 2]>,
    /// Points to mark.
    pub points: Vec<[f32; 3]>,
    /// One line naming the selection, shown under the view.
    pub description: String,
    /// UIX-35: where the click met the model (`None` for a box region).
    pub hit: Option<[f64; 3]>,
    /// UIX-35: for a cell, the mesh face the click met (an index into the mesh's faces).
    pub cell_face: Option<usize>,
}

/// The highlighted triangles drawn for a region stop here, so a huge box select still draws
/// within the frame budget (the selection itself keeps every entity).
pub const MAX_HIGHLIGHT_TRIANGLES: usize = 200_000;

/// A named group of surface triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub triangles: Vec<u32>,
}

/// The mesh's cells as the view sees them: the boundary faces (fan-triangulated, each
/// triangle tagged with the cell that owns its face) and each cell's centre.
#[derive(Clone, Debug)]
pub struct CellScene {
    pub topology: Arc<PolyTopology>,
    triangles: Vec<[[f64; 3]; 3]>,
    triangle_cell: Vec<usize>,
    /// Each triangle's mesh face.
    triangle_face: Vec<usize>,
    pub centres: Vec<[f64; 3]>,
}

impl CellScene {
    pub fn new(topology: Arc<PolyTopology>) -> Self {
        let n_cells = topology.n_cells();
        let mut sums = vec![[0.0f64; 3]; n_cells];
        let mut counts = vec![0usize; n_cells];
        let mut triangles = Vec::new();
        let mut triangle_cell = Vec::new();
        let mut triangle_face = Vec::new();
        let n_internal = topology.neighbour.len();
        for (f, face) in topology.faces.iter().enumerate() {
            let centre = face_centre(&topology.points, face);
            let mut owners = vec![topology.owner[f]];
            if let Some(&n) = topology.neighbour.get(f) {
                owners.push(n);
            }
            for c in owners {
                for a in 0..3 {
                    sums[c][a] += centre[a];
                }
                counts[c] += 1;
            }
            if f >= n_internal && face.len() >= 3 {
                let p0 = topology.points[face[0]];
                for k in 1..face.len() - 1 {
                    triangles.push([p0, topology.points[face[k]], topology.points[face[k + 1]]]);
                    triangle_cell.push(topology.owner[f]);
                    triangle_face.push(f);
                }
            }
        }
        let centres = sums
            .iter()
            .zip(&counts)
            .map(|(s, &n)| s.map(|v| v / n.max(1) as f64))
            .collect();
        Self {
            topology,
            triangles,
            triangle_cell,
            triangle_face,
            centres,
        }
    }

    fn highlight(&self, cells: &[usize]) -> Vec<[[f32; 3]; 3]> {
        let mesh = self.topology.highlight_cells(cells).mesh;
        mesh_triangles(&mesh, 0..mesh.triangles.len() as u32)
    }
}

/// Everything one 3D view can pick from.
#[derive(Clone, Debug)]
pub struct PickScene {
    pub mesh: TriangleMesh,
    pub parts: Vec<Part>,
    part_of: Vec<Option<usize>>,
    pub cells: Option<CellScene>,
    /// The welded edges (by welded vertex ids, `edge_key64`) that are feature edges, sorted.
    feature_edges: Vec<u64>,
    /// Each mesh vertex's welded id (an STL repeats a corner once per triangle).
    welded: Vec<usize>,
}

impl PickScene {
    /// `named_parts` are the project's patches (each a list of triangle indices). Triangles in
    /// no patch are grouped by connectivity into parts named "Surface 1", "Surface 2", …, so a
    /// fresh import of two separate bodies offers two parts.
    pub fn new(
        mesh: TriangleMesh,
        named_parts: &[(String, Vec<u32>)],
        cells: Option<CellScene>,
    ) -> Self {
        let welded = weld(&mesh);
        let n = mesh.triangles.len();
        let mut part_of = vec![None; n];
        let mut parts = Vec::new();
        for (name, triangles) in named_parts {
            let index = parts.len();
            let valid: Vec<u32> = triangles
                .iter()
                .copied()
                .filter(|&t| (t as usize) < n)
                .collect();
            for &t in &valid {
                part_of[t as usize].get_or_insert(index);
            }
            parts.push(Part {
                name: name.clone(),
                triangles: valid,
            });
        }
        let named_count = parts.len();
        // Every triangle edge by welded vertex ids, as (key, triangle) sorted by key: a run of
        // equal keys is the triangles that share one edge. (A map of vectors per edge needs
        // gigabytes and half a minute at 10 million triangles, GEO-16.)
        let mut edges: Vec<(u64, u32)> = Vec::with_capacity(n * 3);
        for (t, tri) in mesh.triangles.iter().enumerate() {
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                edges.push((
                    edge_key64(welded[tri[i] as usize], welded[tri[j] as usize]),
                    t as u32,
                ));
            }
        }
        edges.sort_unstable();
        let runs = |edges: &[(u64, u32)]| -> Vec<(usize, usize)> {
            let mut runs = Vec::new();
            let mut start = 0;
            while start < edges.len() {
                let mut end = start + 1;
                while end < edges.len() && edges[end].0 == edges[start].0 {
                    end += 1;
                }
                runs.push((start, end));
                start = end;
            }
            runs
        };
        let runs = runs(&edges);
        // Connected components of the unassigned triangles: triangles that share an edge are
        // joined (never across a named part), and each component becomes a "Surface N", numbered
        // by its lowest triangle.
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(parent: &mut [u32], mut x: u32) -> u32 {
            while parent[x as usize] != x {
                parent[x as usize] = parent[parent[x as usize] as usize];
                x = parent[x as usize];
            }
            x
        }
        for &(start, end) in &runs {
            let mut first: Option<u32> = None;
            for &(_, t) in &edges[start..end] {
                if part_of[t as usize].is_some() {
                    continue;
                }
                match first {
                    None => first = Some(t),
                    Some(f) => {
                        let (rf, rt) = (find(&mut parent, f), find(&mut parent, t));
                        if rf != rt {
                            parent[rt as usize] = rf;
                        }
                    }
                }
            }
        }
        let mut component_part: HashMap<u32, usize> = HashMap::new();
        let mut surface_number = 0;
        for (t, assigned) in part_of.iter().enumerate() {
            if assigned.is_some() {
                continue;
            }
            let root = find(&mut parent, t as u32);
            let index = *component_part.entry(root).or_insert_with(|| {
                surface_number += 1;
                parts.push(Part {
                    name: ui_text::tr!("picking.surface", surface_number = surface_number),
                    triangles: Vec::new(),
                });
                parts.len() - 1
            });
            parts[index].triangles.push(t as u32);
        }
        for (index, part) in parts.iter().enumerate().skip(named_count) {
            for &t in &part.triangles {
                part_of[t as usize] = Some(index);
            }
        }
        let normal = |t: u32| {
            let [a, b, c] = mesh.triangles[t as usize].map(|i| to64(mesh.vertices[i as usize]));
            normalize(cross(sub(b, a), sub(c, a)))
        };
        let feature_cos = FEATURE_ANGLE_DEGREES.to_radians().cos();
        let feature_edges: Vec<u64> = runs
            .iter()
            .filter(|&&(start, end)| {
                end - start != 2
                    || dot(normal(edges[start].1), normal(edges[start + 1].1)) < feature_cos
            })
            .map(|&(start, _)| edges[start].0)
            .collect();
        Self {
            mesh,
            parts,
            part_of,
            cells,
            feature_edges,
            welded,
        }
    }

    /// The part triangle `t` belongs to.
    pub fn part_of(&self, t: u32) -> Option<usize> {
        self.part_of.get(t as usize).copied().flatten()
    }

    fn triangle(&self, t: usize) -> [[f64; 3]; 3] {
        self.mesh.triangles[t].map(|i| to64(self.mesh.vertices[i as usize]))
    }

    /// The nearest surface triangle a ray hits, and where.
    pub fn ray_hit(&self, origin: [f32; 3], direction: [f32; 3]) -> Option<(usize, [f64; 3])> {
        let (o, d) = (to64(origin), to64(direction));
        let mut best: Option<(usize, f64)> = None;
        for t in 0..self.mesh.triangles.len() {
            if let Some(dist) = ray_triangle(o, d, self.triangle(t)) {
                if best.is_none_or(|(_, b)| dist < b) {
                    best = Some((t, dist));
                }
            }
        }
        best.map(|(t, dist)| (t, add(o, scale(d, dist))))
    }

    /// UIX-36: picks with a click's world-space ray in `mode` (every mode but `BoxRegion`, which
    /// takes a rectangle: `pick_box`). An error says why nothing was picked and what to do.
    pub fn pick_ray(
        &self,
        mode: PickMode,
        origin: [f32; 3],
        direction: [f32; 3],
    ) -> Result<Selection, String> {
        if mode == PickMode::Cell {
            return self.pick_cell(origin, direction);
        }
        if mode == PickMode::BoxRegion {
            return Err(ui_text::tr!("picking.drag_a_rectangle_to_pick_a").to_string());
        }
        let (t, hit) = self
            .ray_hit(origin, direction)
            .ok_or_else(|| ui_text::tr!("picking.the_click_missed_the_model_click").to_string())?;
        let tri = self.mesh.triangles[t];
        let tri_points = self.triangle(t);
        Ok(match mode {
            PickMode::Point => Selection {
                mode,
                picked: Picked::Point(hit),
                triangles: Vec::new(),
                lines: Vec::new(),
                points: vec![to32(hit)],
                description: ui_text::tr!("picking.point_2", hit = format_point(hit)),
                hit: Some(hit),
                cell_face: None,
            },
            PickMode::Edge => {
                let edges: Vec<(usize, usize)> = vec![(0, 1), (1, 2), (2, 0)];
                let is_feature = |&(i, j): &(usize, usize)| {
                    let key =
                        edge_key64(self.welded[tri[i] as usize], self.welded[tri[j] as usize]);
                    self.feature_edges.binary_search(&key).is_ok()
                };
                let feature: Vec<(usize, usize)> =
                    edges.iter().copied().filter(is_feature).collect();
                let candidates = if feature.is_empty() { edges } else { feature };
                let (i, j) = candidates
                    .into_iter()
                    .min_by(|&(a1, b1), &(a2, b2)| {
                        let d1 = point_segment_distance(hit, tri_points[a1], tri_points[b1]);
                        let d2 = point_segment_distance(hit, tri_points[a2], tri_points[b2]);
                        d1.total_cmp(&d2)
                    })
                    .expect("a triangle has three edges");
                let (a, b) = (tri_points[i], tri_points[j]);
                Selection {
                    mode,
                    picked: Picked::Edge { a, b },
                    triangles: Vec::new(),
                    lines: vec![[to32(a), to32(b)]],
                    points: Vec::new(),
                    description: ui_text::tr!(
                        "picking.edge_to",
                        a = format_point(a),
                        b = format_point(b)
                    ),
                    hit: Some(hit),
                    cell_face: None,
                }
            }
            PickMode::Face => Selection {
                mode,
                picked: Picked::Face(t as u32),
                triangles: vec![tri_points.map(to32)],
                lines: Vec::new(),
                points: Vec::new(),
                description: ui_text::tr!("picking.face_2", t = t),
                hit: Some(hit),
                cell_face: None,
            },
            PickMode::Part => {
                let part = self.part_of(t as u32).ok_or_else(|| {
                    ui_text::tr!("picking.that_face_belongs_to_no_part").to_string()
                })?;
                let p = &self.parts[part];
                Selection {
                    mode,
                    picked: Picked::Part(part),
                    triangles: mesh_triangles(&self.mesh, p.triangles.iter().copied()),
                    lines: Vec::new(),
                    points: Vec::new(),
                    description: ui_text::tr!(
                        "picking.part_faces",
                        p = p.name,
                        triangles = p.triangles.len()
                    ),
                    hit: Some(hit),
                    cell_face: None,
                }
            }
            PickMode::Cell | PickMode::BoxRegion => unreachable!("handled above"),
        })
    }

    fn pick_cell(&self, origin: [f32; 3], direction: [f32; 3]) -> Result<Selection, String> {
        let cells = self
            .cells
            .as_ref()
            .ok_or_else(|| ui_text::tr!("picking.there_are_no_mesh_cells_to").to_string())?;
        let (o, d) = (to64(origin), to64(direction));
        let mut best: Option<(usize, f64)> = None;
        for (k, tri) in cells.triangles.iter().enumerate() {
            if let Some(dist) = ray_triangle(o, d, *tri) {
                if best.is_none_or(|(_, b)| dist < b) {
                    best = Some((k, dist));
                }
            }
        }
        let (k, dist) = best
            .ok_or_else(|| ui_text::tr!("picking.the_click_missed_the_mesh_click").to_string())?;
        let cell = cells.triangle_cell[k];
        let hit = [0, 1, 2].map(|a| o[a] + d[a] * dist);
        Ok(Selection {
            mode: PickMode::Cell,
            picked: Picked::Cell(cell),
            triangles: cells.highlight(&[cell]),
            lines: Vec::new(),
            points: Vec::new(),
            description: ui_text::tr!("picking.cell_2", cell = cell),
            hit: Some(hit),
            cell_face: Some(cells.triangle_face[k]),
        })
    }

    /// UIX-36: the box region between screen corners `a` and `b` of a view drawn in `rect`
    /// through `camera` — every surface triangle and mesh cell whose centre the camera shows
    /// inside the rectangle, through the whole depth of the model.
    pub fn pick_box(
        &self,
        camera: &OrbitCamera,
        rect: egui::Rect,
        a: egui::Pos2,
        b: egui::Pos2,
    ) -> Result<Selection, String> {
        let screen_box = egui::Rect::from_two_pos(a, b);
        let inside = |p: [f64; 3]| {
            camera
                .world_to_screen(to32(p), rect)
                .is_some_and(|s| screen_box.contains(s))
        };
        let triangles: Vec<u32> = (0..self.mesh.triangles.len())
            .filter(|&t| {
                let [p, q, r] = self.triangle(t);
                inside(scale(add(add(p, q), r), 1.0 / 3.0))
            })
            .map(|t| t as u32)
            .collect();
        let cells: Vec<usize> = self.cells.as_ref().map_or_else(Vec::new, |c| {
            (0..c.centres.len())
                .filter(|&i| inside(c.centres[i]))
                .collect()
        });
        if triangles.is_empty() && cells.is_empty() {
            return Err(ui_text::tr!("picking.the_rectangle_holds_nothing_drag_it").to_string());
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut grow = |p: [f64; 3]| {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        };
        let highlight = match &self.cells {
            Some(c) if !cells.is_empty() => {
                for &cell in &cells {
                    grow(c.centres[cell]);
                }
                let mut tris = c.highlight(&cells);
                tris.truncate(MAX_HIGHLIGHT_TRIANGLES);
                tris
            }
            _ => {
                for &t in &triangles {
                    for p in self.triangle(t as usize) {
                        grow(p);
                    }
                }
                mesh_triangles(
                    &self.mesh,
                    triangles.iter().copied().take(MAX_HIGHLIGHT_TRIANGLES),
                )
            }
        };
        let description = if cells.is_empty() {
            ui_text::tr!("picking.box_region_faces", triangles = triangles.len())
        } else {
            ui_text::tr!(
                "picking.box_region_cells_faces",
                cells = cells.len(),
                triangles = triangles.len()
            )
        };
        Ok(Selection {
            mode: PickMode::BoxRegion,
            picked: Picked::Region {
                triangles,
                cells,
                min,
                max,
            },
            triangles: highlight,
            lines: Vec::new(),
            points: Vec::new(),
            description,
            hit: None,
            cell_face: None,
        })
    }
}

/// UIX-36: an input that takes an entity picked in the 3D view. Its "Pick" button arms the
/// view in the input's mode; the next pick fills the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickTarget {
    /// Geometry: the material point (locationInMesh).
    MaterialPoint,
    /// Geometry: refinement box N's centre and half-size.
    RefinementBox(usize),
    /// Geometry transform: the Scale/Rotate pivot.
    TransformPivot,
    /// Geometry transform: the mirror plane's position along its axis.
    MirrorPlane,
    /// Geometry: the faces selected for naming as a patch.
    GeometryFaces,
    /// Mesh Resolution: refinement zone `zone`'s coordinates — `slot` 0 is the first point (box
    /// minimum, sphere centre, cylinder start), 1 the second (cylinder end); a box zone takes
    /// both corners from one box region.
    ZoneCoordinates { zone: usize, slot: usize },
    /// Mesh Resolution: box zone N's minimum and maximum corners, from one box region.
    ZoneBox(usize),
    /// Mesh Workspace: the cell set shown, chosen by picking a cell in it.
    CellSet,
    /// GEO-11: measure point 0, 1 or 2 (A, B, C) on the Geometry screen.
    MeasurePoint(u8),
}

impl PickTarget {
    /// The modes the input accepts; the first is the one its button turns on.
    pub fn modes(self) -> &'static [PickMode] {
        match self {
            PickTarget::MaterialPoint
            | PickTarget::TransformPivot
            | PickTarget::MirrorPlane
            | PickTarget::MeasurePoint(_) => &[PickMode::Point],
            PickTarget::RefinementBox(_) => &[PickMode::BoxRegion],
            PickTarget::GeometryFaces => &[PickMode::Face, PickMode::Part, PickMode::BoxRegion],
            PickTarget::ZoneCoordinates { .. } => &[PickMode::Point],
            PickTarget::ZoneBox(_) => &[PickMode::BoxRegion],
            PickTarget::CellSet => &[PickMode::Cell],
        }
    }

    /// The input's name in the button's tooltip and in the "picking" note.
    pub fn describe(self) -> String {
        match self {
            PickTarget::MaterialPoint => ui_text::tr!("picking.the_material_point").to_string(),
            PickTarget::RefinementBox(i) => ui_text::tr!("picking.refinement_box", i = i + 1),
            PickTarget::TransformPivot => ui_text::tr!("picking.the_pivot_point").to_string(),
            PickTarget::MirrorPlane => ui_text::tr!("picking.the_mirror_plane").to_string(),
            PickTarget::GeometryFaces => "faces".to_string(),
            PickTarget::ZoneCoordinates { zone, slot } => {
                ui_text::tr!("picking.zone_point", zone = zone + 1, slot = slot + 1)
            }
            PickTarget::ZoneBox(zone) => ui_text::tr!("picking.zone_corners", zone = zone + 1),
            PickTarget::CellSet => ui_text::tr!("picking.a_cell_of_the_set").to_string(),
            PickTarget::MeasurePoint(i) => {
                ui_text::tr!("picking.measure_point", i = measure_point_name(i))
            }
        }
    }

    /// The point a selection gives this input, when it is a point input.
    pub fn point_of(selection: &Selection) -> Option<[f64; 3]> {
        match &selection.picked {
            Picked::Point(p) => Some(*p),
            Picked::Edge { a, b } => Some(scale(add(*a, *b), 0.5)),
            Picked::Region { min, max, .. } => Some(scale(add(*min, *max), 0.5)),
            _ => None,
        }
    }
}

/// GEO-11: the letter naming measure point `i` (A, B, C).
pub fn measure_point_name(i: u8) -> char {
    (b'A' + i.min(25)) as char
}

/// UIX-36: the "Pick" button beside an entity input. Shows "Picking…" while armed; a click
/// arms (or, when armed, disarms) the input. True when clicked.
pub fn pick_button(ui: &mut egui::Ui, target: PickTarget, armed: Option<PickTarget>) -> bool {
    let is_armed = armed == Some(target);
    let text = if is_armed {
        ui_text::tr!("picking.picking")
    } else {
        ui_text::tr!("picking.pick")
    };
    ui.button(text)
        .on_hover_text(ui_text::tr!(
            "picking.pick_in_the_3d_view_esc",
            describe = target.describe(),
            label = target.modes()[0].label().to_lowercase()
        ))
        .clicked()
}

/// UIX-36.3: every input that takes an entity, by screen — each has a "Pick" button
/// (`pick_button`) wired to the 3D view of its screen.
pub const ENTITY_INPUTS: [(ui_text::Text, ui_text::Text); 7] = [
    (
        ui_text::text!("picking.geometry"),
        ui_text::text!("picking.material_point"),
    ),
    (
        ui_text::text!("picking.geometry"),
        ui_text::text!("picking.refinement_box_centre_and_half_size"),
    ),
    (
        ui_text::text!("picking.geometry"),
        ui_text::text!("picking.transform_pivot_scale_rotate"),
    ),
    (
        ui_text::text!("picking.geometry"),
        ui_text::text!("picking.mirror_plane_position"),
    ),
    (
        ui_text::text!("picking.geometry"),
        ui_text::text!("picking.faces_to_name_as_a_patch"),
    ),
    (
        ui_text::text!("picking.mesh"),
        ui_text::text!("picking.refinement_zone_coordinates_box_sphere"),
    ),
    (
        ui_text::text!("picking.mesh"),
        ui_text::text!("picking.cell_set_shown_in_the_view"),
    ),
];

/// Two faces meeting at more than this angle make their shared edge a feature edge.
pub const FEATURE_ANGLE_DEGREES: f64 = 30.0;

/// An edge by its two welded vertex ids as one integer, smaller id first.
fn edge_key64(a: usize, b: usize) -> u64 {
    (a.min(b) as u64) << 32 | a.max(b) as u64
}

/// Gives every vertex the id of the first vertex at the same position (to within a millionth
/// of the model's size), so triangles of an unwelded STL still share their edges.
fn weld(mesh: &TriangleMesh) -> Vec<usize> {
    if mesh.vertices.is_empty() {
        return Vec::new();
    }
    let bbox = mesh.bounding_box();
    let size = (0..3)
        .map(|a| bbox.extent(a))
        .fold(0.0f32, f32::max)
        .max(1e-12);
    let cell = f64::from(size) * 1e-6;
    let mut first: HashMap<[i64; 3], usize> = HashMap::new();
    mesh.vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let key = v.map(|c| (f64::from(c) / cell).round() as i64);
            *first.entry(key).or_insert(i)
        })
        .collect()
}

fn mesh_triangles(mesh: &TriangleMesh, triangles: impl Iterator<Item = u32>) -> Vec<[[f32; 3]; 3]> {
    triangles
        .filter_map(|t| mesh.triangles.get(t as usize))
        .map(|tri| tri.map(|i| mesh.vertices[i as usize]))
        .collect()
}

fn face_centre(points: &[[f64; 3]], face: &[usize]) -> [f64; 3] {
    let mut c = [0.0; 3];
    for &p in face {
        c = add(c, points[p]);
    }
    scale(c, 1.0 / face.len().max(1) as f64)
}

pub fn format_point(p: [f64; 3]) -> String {
    format!("{:.4}, {:.4}, {:.4}", p[0], p[1], p[2])
}

/// Möller–Trumbore: the distance along the ray to where it crosses the triangle (either side).
fn ray_triangle(o: [f64; 3], d: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> Option<f64> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-14 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, a);
    let u = dot(s, p) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 0.0).then_some(t)
}

fn point_segment_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    let t = if len2 > 0.0 {
        (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = add(a, scale(ab, t));
    let diff = sub(p, closest);
    dot(diff, diff).sqrt()
}

fn to64(v: [f32; 3]) -> [f64; 3] {
    v.map(f64::from)
}
fn to32(v: [f64; 3]) -> [f32; 3] {
    v.map(|c| c as f32)
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    a.map(|c| c * s)
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalize(a: [f64; 3]) -> [f64; 3] {
    let len = dot(a, a).sqrt();
    if len > 0.0 {
        scale(a, 1.0 / len)
    } else {
        a
    }
}

#[cfg(test)]
#[path = "picking_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "picking_wiring_tests.rs"]
mod wiring_tests;
