//! UIX-36.1 / 36.2 / 36.4: scripted clicks in all six pick modes on the unit cube and a sphere,
//! box selects with known cell counts (one on a real OpenFOAM v2406 blockMesh), and the time to
//! the highlight. Every click goes through the viewport's own camera (world point -> screen ->
//! ray), as a real click does.

use super::*;
use crate::viewport::MeshViewport;
use std::path::PathBuf;

const SPHERE_CENTRE: [f64; 3] = [3.0, 0.5, 0.5];
const SPHERE_RADIUS: f64 = 0.5;

fn rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

/// The unit cube [0,1]^3, 8 shared corners, two triangles per side.
fn unit_cube(offset: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut v = Vec::new();
    for i in 0..8u32 {
        v.push([(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32]);
    }
    let quads = [
        [0, 2, 6, 4], // x = 0
        [1, 5, 7, 3], // x = 1
        [0, 4, 5, 1], // y = 0
        [2, 3, 7, 6], // y = 1
        [0, 1, 3, 2], // z = 0
        [4, 6, 7, 5], // z = 1
    ];
    let mut t = Vec::new();
    for q in quads {
        t.push([q[0] + offset, q[1] + offset, q[2] + offset]);
        t.push([q[0] + offset, q[2] + offset, q[3] + offset]);
    }
    (v, t)
}

/// A UV sphere (24 around, 12 from pole to pole) at `SPHERE_CENTRE`.
fn sphere(offset: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let (n_lon, n_lat) = (24u32, 12u32);
    let mut v = Vec::new();
    for j in 0..=n_lat {
        let theta = std::f64::consts::PI * j as f64 / n_lat as f64;
        for i in 0..n_lon {
            let phi = 2.0 * std::f64::consts::PI * i as f64 / n_lon as f64;
            v.push([
                (SPHERE_CENTRE[0] + SPHERE_RADIUS * theta.sin() * phi.cos()) as f32,
                (SPHERE_CENTRE[1] + SPHERE_RADIUS * theta.cos()) as f32,
                (SPHERE_CENTRE[2] + SPHERE_RADIUS * theta.sin() * phi.sin()) as f32,
            ]);
        }
    }
    let id = |i: u32, j: u32| offset + j * n_lon + (i % n_lon);
    let mut t = Vec::new();
    for j in 0..n_lat {
        for i in 0..n_lon {
            let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
            if j != 0 {
                t.push([a, b, c]);
            }
            if j != n_lat - 1 {
                t.push([a, c, d]);
            }
        }
    }
    (v, t)
}

/// The cube and the sphere in one surface: triangles 0..12 are the cube's.
fn cube_and_sphere() -> TriangleMesh {
    let (mut vertices, mut triangles) = unit_cube(0);
    let (sv, st) = sphere(vertices.len() as u32);
    vertices.extend(sv);
    triangles.extend(st);
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// Looks at the cube and the sphere side by side from the front (+z), a little above.
fn camera() -> OrbitCamera {
    OrbitCamera {
        yaw: 0.25,
        pitch: 0.35,
        distance: 7.0,
        pivot: [1.75, 0.5, 0.5],
    }
}

/// An n x n x n hex block on the unit cube, in OpenFOAM's layout (internal faces first, then
/// the boundary faces), with cell (i, j, k) numbered i + n (j + n k).
fn hex_block(n: usize) -> PolyTopology {
    let p = |i: usize, j: usize, k: usize| i + (n + 1) * (j + (n + 1) * k);
    let c = |i: usize, j: usize, k: usize| i + n * (j + n * k);
    let mut points = Vec::new();
    for k in 0..=n {
        for j in 0..=n {
            for i in 0..=n {
                points.push([
                    i as f64 / n as f64,
                    j as f64 / n as f64,
                    k as f64 / n as f64,
                ]);
            }
        }
    }
    let mut internal = Vec::new();
    let mut boundary = Vec::new();
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                // The face on the +x, +y, +z side of each cell.
                let faces = [
                    (
                        vec![
                            p(i + 1, j, k),
                            p(i + 1, j + 1, k),
                            p(i + 1, j + 1, k + 1),
                            p(i + 1, j, k + 1),
                        ],
                        i + 1 < n,
                        c(i + 1, j, k.min(n - 1)),
                    ),
                    (
                        vec![
                            p(i, j + 1, k),
                            p(i, j + 1, k + 1),
                            p(i + 1, j + 1, k + 1),
                            p(i + 1, j + 1, k),
                        ],
                        j + 1 < n,
                        c(i, (j + 1).min(n - 1), k),
                    ),
                    (
                        vec![
                            p(i, j, k + 1),
                            p(i + 1, j, k + 1),
                            p(i + 1, j + 1, k + 1),
                            p(i, j + 1, k + 1),
                        ],
                        k + 1 < n,
                        c(i, j, (k + 1).min(n - 1)),
                    ),
                ];
                for (face, inner, neighbour) in faces {
                    if inner {
                        internal.push((face, c(i, j, k), neighbour));
                    } else {
                        boundary.push((face, c(i, j, k)));
                    }
                }
                if i == 0 {
                    boundary.push((
                        vec![
                            p(0, j, k),
                            p(0, j, k + 1),
                            p(0, j + 1, k + 1),
                            p(0, j + 1, k),
                        ],
                        c(i, j, k),
                    ));
                }
                if j == 0 {
                    boundary.push((
                        vec![
                            p(i, 0, k),
                            p(i + 1, 0, k),
                            p(i + 1, 0, k + 1),
                            p(i, 0, k + 1),
                        ],
                        c(i, j, k),
                    ));
                }
                if k == 0 {
                    boundary.push((
                        vec![
                            p(i, j, 0),
                            p(i, j + 1, 0),
                            p(i + 1, j + 1, 0),
                            p(i + 1, j, 0),
                        ],
                        c(i, j, k),
                    ));
                }
            }
        }
    }
    let mut faces = Vec::new();
    let mut owner = Vec::new();
    let mut neighbour = Vec::new();
    for (f, o, nb) in internal {
        faces.push(f);
        owner.push(o);
        neighbour.push(nb);
    }
    for (f, o) in boundary {
        faces.push(f);
        owner.push(o);
    }
    PolyTopology {
        points,
        faces,
        owner,
        neighbour,
    }
}

fn eye(camera: &OrbitCamera) -> [f64; 3] {
    to64(camera.screen_to_ray(rect().center(), rect()).0)
}

/// A viewport looking through `camera`, picking from `scene` in `mode`.
fn make_view(scene: PickScene, camera: OrbitCamera, mode: PickMode) -> MeshViewport {
    let mut view = MeshViewport::new();
    *view.camera_mut() = camera;
    view.set_pick_scene(Some(Arc::new(scene)));
    view.set_pick_mode(Some(mode));
    view
}

/// Clicks where world point `target` shows on screen; the picked entity.
fn click(view: &mut MeshViewport, target: [f64; 3]) -> Picked {
    let screen = view
        .camera()
        .world_to_screen(to32(target), rect())
        .expect("the target is in front of the camera");
    assert!(
        view.pick_at(screen, rect()),
        "the click at {target:?} picked nothing"
    );
    view.selection().expect("a selection").picked.clone()
}

/// The surface triangles that face the camera, as (index, corners); the cube's first.
fn front_triangles(mesh: &TriangleMesh, camera: &OrbitCamera) -> Vec<(u32, [[f64; 3]; 3])> {
    let eye = eye(camera);
    mesh.triangles
        .iter()
        .enumerate()
        .filter_map(|(t, tri)| {
            let pts = tri.map(|i| to64(mesh.vertices[i as usize]));
            let centroid = scale(add(add(pts[0], pts[1]), pts[2]), 1.0 / 3.0);
            let body = if t < 12 {
                [0.5, 0.5, 0.5]
            } else {
                SPHERE_CENTRE
            };
            let outward = sub(centroid, body);
            // Facing the camera, and not a sliver seen edge-on.
            let n = normalize(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])));
            let n = if dot(n, outward) < 0.0 {
                scale(n, -1.0)
            } else {
                n
            };
            let view_dir = normalize(sub(eye, centroid));
            (dot(n, view_dir) > 0.15).then_some((t as u32, pts))
        })
        .collect()
}

/// 10 front-facing triangles of the cube and 10 of the sphere (spread over each).
fn twenty_targets(mesh: &TriangleMesh, camera: &OrbitCamera) -> Vec<(u32, [[f64; 3]; 3])> {
    let front = front_triangles(mesh, camera);
    let (cube, sphere): (Vec<_>, Vec<_>) = front.into_iter().partition(|(t, _)| *t < 12);
    assert!(
        cube.len() >= 6 && sphere.len() >= 10,
        "{} {}",
        cube.len(),
        sphere.len()
    );
    let mut out = Vec::new();
    for k in 0..10 {
        out.push(cube[k % cube.len()]);
    }
    let step = sphere.len() / 10;
    for k in 0..10 {
        out.push(sphere[k * step]);
    }
    out
}

/// Ten interior points of a triangle, by barycentric weights.
const WEIGHTS: [[f64; 3]; 10] = [
    [0.2, 0.3, 0.5],
    [0.5, 0.3, 0.2],
    [0.3, 0.5, 0.2],
    [0.6, 0.2, 0.2],
    [0.2, 0.6, 0.2],
    [0.2, 0.2, 0.6],
    [0.34, 0.33, 0.33],
    [0.45, 0.45, 0.1],
    [0.1, 0.45, 0.45],
    [0.45, 0.1, 0.45],
];

fn barycentric([a, b, c]: [[f64; 3]; 3], w: [f64; 3]) -> [f64; 3] {
    add(add(scale(a, w[0]), scale(b, w[1])), scale(c, w[2]))
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// UIX-36.1 (point): 20 clicks, each picks the clicked surface point.
#[test]
fn uix_36_1_point_mode_picks_the_clicked_point_in_20_of_20_clicks() {
    let mesh = cube_and_sphere();
    let mut view = make_view(
        PickScene::new(mesh.clone(), &[], None),
        camera(),
        PickMode::Point,
    );
    let mut wrong = 0;
    for (k, (_, tri)) in twenty_targets(&mesh, &camera()).into_iter().enumerate() {
        let target = barycentric(tri, WEIGHTS[k % 10]);
        match click(&mut view, target) {
            Picked::Point(p) if distance(p, target) < 1e-3 => {}
            other => {
                wrong += 1;
                eprintln!("click {k}: wanted {target:?}, got {other:?}");
            }
        }
    }
    assert_eq!(wrong, 0);
}

/// UIX-36.1 (face): 20 clicks, each picks the clicked triangle.
#[test]
fn uix_36_1_face_mode_picks_the_clicked_face_in_20_of_20_clicks() {
    let mesh = cube_and_sphere();
    let mut view = make_view(
        PickScene::new(mesh.clone(), &[], None),
        camera(),
        PickMode::Face,
    );
    let targets = twenty_targets(&mesh, &camera());
    let wrong = targets
        .iter()
        .enumerate()
        .filter(|(k, (t, tri))| {
            click(&mut view, barycentric(*tri, WEIGHTS[k % 10])) != Picked::Face(*t)
        })
        .count();
    assert_eq!(wrong, 0);
    // The highlight is exactly the picked triangle.
    let last = targets.last().unwrap();
    assert_eq!(view.selection().unwrap().triangles, vec![last.1.map(to32)]);
}

/// UIX-36.1 (edge): 20 clicks just inside a face beside one of its edges pick that edge — on
/// the cube always a real cube edge (a feature edge), never the diagonal between two triangles.
#[test]
fn uix_36_1_edge_mode_picks_the_edge_beside_the_click_in_20_of_20_clicks() {
    let mesh = cube_and_sphere();
    let mut view = make_view(
        PickScene::new(mesh.clone(), &[], None),
        camera(),
        PickMode::Edge,
    );
    let mut wrong = 0;
    for (k, (t, tri)) in twenty_targets(&mesh, &camera()).into_iter().enumerate() {
        // On the cube, the edges that are cube edges: not the diagonal (the longest side).
        let sides = [(0, 1), (1, 2), (2, 0)];
        let candidates: Vec<(usize, usize)> = if t < 12 {
            sides
                .into_iter()
                .filter(|&(i, j)| distance(tri[i], tri[j]) < 1.2)
                .collect()
        } else {
            sides.to_vec()
        };
        let (i, j) = candidates[k % candidates.len()];
        let opposite = 3 - i - j;
        let mid = scale(add(tri[i], tri[j]), 0.5);
        let target = add(mid, scale(sub(tri[opposite], mid), 0.1));
        let want = (tri[i], tri[j]);
        match click(&mut view, target) {
            Picked::Edge { a, b }
                if (distance(a, want.0) < 1e-5 && distance(b, want.1) < 1e-5)
                    || (distance(a, want.1) < 1e-5 && distance(b, want.0) < 1e-5) => {}
            other => {
                wrong += 1;
                eprintln!("click {k}: wanted {want:?}, got {other:?}");
            }
        }
    }
    assert_eq!(wrong, 0);
}

/// UIX-36.1 (part): with no patches named yet, the cube and the sphere are two parts; 20 clicks
/// pick the body clicked. A named patch is a part of its own.
#[test]
fn uix_36_1_part_mode_picks_the_clicked_body_in_20_of_20_clicks() {
    let mesh = cube_and_sphere();
    let scene = PickScene::new(mesh.clone(), &[], None);
    assert_eq!(scene.parts.len(), 2);
    assert_eq!(scene.parts[0].triangles, (0..12).collect::<Vec<u32>>());
    let mut view = make_view(scene, camera(), PickMode::Part);
    let wrong = twenty_targets(&mesh, &camera())
        .iter()
        .enumerate()
        .filter(|(k, (t, tri))| {
            let want = if *t < 12 { 0 } else { 1 };
            click(&mut view, barycentric(*tri, WEIGHTS[k % 10])) != Picked::Part(want)
        })
        .count();
    assert_eq!(wrong, 0);

    // The cube's top named "outlet": clicking it picks that patch; the rest of the cube is
    // still one surface.
    let named = vec![("outlet".to_string(), vec![6u32, 7])];
    let scene = PickScene::new(mesh, &named, None);
    assert_eq!(scene.parts[0].name, "outlet");
    assert_eq!(scene.parts.len(), 3);
    let mut view = make_view(scene, camera(), PickMode::Part);
    let top = view.pick_scene().unwrap().triangle(6);
    assert_eq!(
        click(&mut view, barycentric(top, WEIGHTS[0])),
        Picked::Part(0)
    );
    assert_eq!(view.selection().unwrap().triangles.len(), 2);
}

/// UIX-36.1 (cell): on a 4 x 4 x 4 hex mesh of the unit cube, 20 clicks on boundary faces
/// pick the cell behind each face. The cube in front of the sphere has no cells to pick.
#[test]
fn uix_36_1_cell_mode_picks_the_clicked_cell_in_20_of_20_clicks() {
    let n = 4;
    let cells = CellScene::new(Arc::new(hex_block(n)));
    let (v, t) = unit_cube(0);
    let scene = PickScene::new(
        TriangleMesh {
            vertices: v,
            triangles: t,
        },
        &[],
        Some(cells),
    );
    let cam = OrbitCamera {
        yaw: 0.6,
        pitch: 0.5,
        distance: 4.0,
        pivot: [0.5, 0.5, 0.5],
    };
    let mut view = make_view(scene, cam, PickMode::Cell);
    let h = 1.0 / n as f64;
    let mut wrong = 0;
    for k in 0..20 {
        let (a, b) = (k % n, (k / n) % n);
        let (target, want) = match k % 3 {
            // The +z side (cell k = n-1), the +x side (i = n-1), the +y side (j = n-1).
            0 => (
                [(a as f64 + 0.3) * h, (b as f64 + 0.6) * h, 1.0],
                a + n * (b + n * (n - 1)),
            ),
            1 => (
                [1.0, (a as f64 + 0.4) * h, (b as f64 + 0.7) * h],
                (n - 1) + n * (a + n * b),
            ),
            _ => (
                [(a as f64 + 0.5) * h, 1.0, (b as f64 + 0.5) * h],
                a + n * ((n - 1) + n * b),
            ),
        };
        match click(&mut view, target) {
            Picked::Cell(c) if c == want => {}
            other => {
                wrong += 1;
                eprintln!("click {k}: wanted cell {want}, got {other:?}");
            }
        }
    }
    assert_eq!(wrong, 0);
    // The highlight is the picked cell's six faces (two triangles each).
    assert_eq!(view.selection().unwrap().triangles.len(), 12);

    let mut no_mesh = make_view(
        PickScene::new(cube_and_sphere(), &[], None),
        camera(),
        PickMode::Cell,
    );
    let centre = no_mesh
        .camera()
        .world_to_screen([0.5, 0.5, 1.0], rect())
        .unwrap();
    assert!(!no_mesh.pick_at(centre, rect()));
    assert!(no_mesh
        .pick_message()
        .unwrap()
        .contains("Generate the mesh first"));
}

/// Looks straight down -z at the unit cube from far away, so perspective barely shifts depth.
fn top_camera(pivot: [f32; 3]) -> OrbitCamera {
    OrbitCamera {
        yaw: 0.0,
        pitch: 0.0,
        distance: 20.0,
        pivot,
    }
}

/// UIX-36.1 (box region): 20 drags over column ranges of a 10 x 10 x 10 hex block each select
/// every cell in those columns, through the whole depth.
#[test]
fn uix_36_1_box_region_mode_selects_the_reference_cells_in_20_of_20_drags() {
    let n = 10;
    let (v, t) = unit_cube(0);
    let scene = PickScene::new(
        TriangleMesh {
            vertices: v,
            triangles: t,
        },
        &[],
        Some(CellScene::new(Arc::new(hex_block(n)))),
    );
    let mut view = make_view(scene, top_camera([0.5, 0.5, 0.5]), PickMode::BoxRegion);
    let mut wrong = 0;
    for k in 0..20usize {
        let (i0, j0) = (k % 5, (k * 3) % 5);
        let (i1, j1) = (i0 + 1 + k % 5, j0 + 2 + k % 4);
        let (i1, j1) = (i1.min(n), j1.min(n));
        let corner = |i: usize, j: usize| {
            view.camera()
                .world_to_screen([i as f32 / n as f32, j as f32 / n as f32, 0.5], rect())
                .unwrap()
        };
        let (a, b) = (corner(i0, j0), corner(i1, j1));
        assert!(view.pick_box(a, b, rect()));
        let Picked::Region { cells, .. } = &view.selection().unwrap().picked else {
            panic!("not a region");
        };
        let mut want: Vec<usize> = Vec::new();
        for kk in 0..n {
            for j in j0..j1 {
                for i in i0..i1 {
                    want.push(i + n * (j + n * kk));
                }
            }
        }
        want.sort_unstable();
        if *cells != want {
            wrong += 1;
            eprintln!("drag {k}: wanted {} cells, got {}", want.len(), cells.len());
        }
    }
    assert_eq!(wrong, 0);
}

fn golden_sheared_mesh() -> PolyTopology {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../meshing/tests/golden/issue-112/sheared-asc-v2406");
    PolyTopology::load(&dir).expect("the golden v2406 blockMesh loads")
}

/// UIX-36.2: a box select over a known region of a real blockMesh (OpenFOAM v2406, the 4 x 4
/// x 1 block sheared row by row, from the issue #112 golden files) returns the reference count
/// from its blockMeshDict: the first two rows are 8 cells, and x 0..1.5 of the first row holds
/// the 3 cells whose centres are at x 0.875, 1.125 and 1.375.
#[test]
fn uix_36_2_box_select_on_a_real_blockmesh_returns_the_reference_cell_count() {
    let topology = golden_sheared_mesh();
    assert_eq!(topology.n_cells(), 16);
    let cells = CellScene::new(Arc::new(topology));
    let empty = TriangleMesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    let mut view = make_view(
        PickScene::new(empty, &[], Some(cells)),
        top_camera([3.5, 0.5, 0.5]),
        PickMode::BoxRegion,
    );
    let at = |view: &MeshViewport, x: f32, y: f32| {
        view.camera().world_to_screen([x, y, 0.5], rect()).unwrap()
    };
    for ((x0, y0, x1, y1), reference) in [
        ((-0.1, -0.05, 7.1, 0.5), 8),
        ((0.0, 0.0, 1.5, 0.25), 3),
        ((-0.1, -0.05, 7.1, 1.05), 16),
    ] {
        let (a, b) = (at(&view, x0, y0), at(&view, x1, y1));
        assert!(view.pick_box(a, b, rect()));
        let Picked::Region { cells, .. } = &view.selection().unwrap().picked else {
            panic!("not a region");
        };
        assert_eq!(cells.len(), reference, "box ({x0}, {y0}) to ({x1}, {y1})");
    }
}

/// UIX-36.4: from the click to the highlight geometry being ready takes under 100 ms, in every
/// mode, on the cube-and-sphere surface and a 20 x 20 x 20 hex block (8,000 cells). The view
/// draws the highlight on the frame of the click (`paint_selection`), so this is the delay.
#[test]
fn uix_36_4_the_highlight_is_ready_within_100_ms_of_the_click() {
    let n = 20;
    let (v, t) = unit_cube(0);
    let scene = Arc::new(PickScene::new(
        TriangleMesh {
            vertices: v,
            triangles: t,
        },
        &[],
        Some(CellScene::new(Arc::new(hex_block(n)))),
    ));
    let surface = Arc::new(PickScene::new(cube_and_sphere(), &[], None));
    for mode in PickMode::ALL {
        let scene = if mode == PickMode::Cell || mode == PickMode::BoxRegion {
            Arc::clone(&scene)
        } else {
            Arc::clone(&surface)
        };
        let mut view = MeshViewport::new();
        *view.camera_mut() = if Arc::ptr_eq(&scene, &surface) {
            camera()
        } else {
            top_camera([0.5, 0.5, 0.5])
        };
        view.set_pick_scene(Some(scene));
        view.set_pick_mode(Some(mode));
        let target = view
            .camera()
            .world_to_screen([0.45, 0.55, 1.0], rect())
            .unwrap();
        let started = std::time::Instant::now();
        let picked = if mode == PickMode::BoxRegion {
            view.pick_box(target, target + egui::vec2(120.0, 80.0), rect())
        } else {
            view.pick_at(target, rect())
        };
        let elapsed = started.elapsed();
        assert!(picked, "{mode:?}: {:?}", view.pick_message());
        let selection = view.take_new_selection().expect("a new selection");
        assert!(
            !selection.triangles.is_empty()
                || !selection.lines.is_empty()
                || !selection.points.is_empty(),
            "{mode:?} has nothing to highlight"
        );
        assert!(elapsed.as_millis() < 100, "{mode:?} took {elapsed:?}");
    }
}

/// The real click path: in Point mode a primary click on the view picks; in Box region mode a
/// primary drag draws the box and picks, and does not turn the view.
#[test]
fn uix_36_clicks_and_drags_on_the_viewport_pick() {
    use egui::{Event, PointerButton, RawInput};
    let ctx = egui::Context::default();
    let mut view = make_view(
        PickScene::new(cube_and_sphere(), &[], None),
        camera(),
        PickMode::Point,
    );
    let frame = |view: &mut MeshViewport, events: Vec<Event>| -> egui::Rect {
        let mut drawn_rect = egui::Rect::NOTHING;
        let input = RawInput {
            screen_rect: Some(rect()),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                drawn_rect = view.ui_with_response(ui, None).rect;
            });
        });
        drawn_rect
    };
    let drawn_rect = frame(&mut view, Vec::new());
    let target = view
        .camera()
        .world_to_screen([0.5, 0.5, 1.0], drawn_rect)
        .unwrap();
    let press = |pos: egui::Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(
        &mut view,
        vec![Event::PointerMoved(target), press(target, true)],
    );
    frame(&mut view, vec![press(target, false)]);
    let Some(Picked::Point(p)) = view.selection().map(|s| s.picked.clone()) else {
        panic!("the click picked no point: {:?}", view.pick_message());
    };
    assert!(distance(p, [0.5, 0.5, 1.0]) < 1e-3, "{p:?}");

    view.set_pick_mode(Some(PickMode::BoxRegion));
    let yaw = view.camera().yaw;
    let a = view
        .camera()
        .world_to_screen([0.1, 0.1, 1.0], drawn_rect)
        .unwrap();
    let b = view
        .camera()
        .world_to_screen([0.9, 0.9, 1.0], drawn_rect)
        .unwrap();
    frame(&mut view, vec![Event::PointerMoved(a), press(a, true)]);
    let mid = a + (b - a) * 0.5;
    frame(&mut view, vec![Event::PointerMoved(mid)]);
    frame(&mut view, vec![Event::PointerMoved(b)]);
    frame(&mut view, vec![press(b, false)]);
    assert_eq!(view.camera().yaw, yaw, "a box drag must not turn the view");
    let Some(Picked::Region { triangles, .. }) = view.selection().map(|s| s.picked.clone()) else {
        panic!("the drag picked no region: {:?}", view.pick_message());
    };
    // The cube's front (+z) side is triangles 10 and 11; their centres are inside the box.
    assert!(
        triangles.contains(&10) && triangles.contains(&11),
        "{triangles:?}"
    );
}
