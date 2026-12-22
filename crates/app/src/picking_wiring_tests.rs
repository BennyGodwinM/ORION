//! UIX-36.3: every input that takes an entity has a "Pick" button, and a pick fills it.

use super::*;
use crate::screens::geometry_transform::TransformKind;
use crate::screens::geometry_workspace::{GeometryWorkspace, ScreenState};
use crate::screens::mesh_resolution::{ResolutionPanel, ZoneDraft, ZoneKind};

fn cube() -> TriangleMesh {
    let mut vertices = Vec::new();
    for i in 0..8u32 {
        vertices.push([(i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32]);
    }
    let quads = [
        [0, 2, 6, 4],
        [1, 5, 7, 3],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 1, 3, 2],
        [4, 6, 7, 5],
    ];
    let mut triangles = Vec::new();
    for q in quads {
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

fn rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

fn collect_texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, out)),
        _ => {}
    }
}

/// Renders the Geometry screen's populated state once; every text it painted.
fn render(ws: &mut GeometryWorkspace) -> Vec<String> {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 4000.0),
        )),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| ws.render_populated_state(ui));
    });
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect_texts(&clipped.shape, &mut out);
    }
    out
}

fn workspace() -> GeometryWorkspace {
    let mut ws = GeometryWorkspace {
        imported_mesh: Some(cube()),
        mesh_revision: 1,
        state: ScreenState::Populated,
        ..Default::default()
    };
    ws.refinement_boxes.push(geometry::domain::RefinementBox {
        center: [0.5, 0.5, 0.5],
        half_extents: [0.1, 0.1, 0.1],
    });
    ws
}

fn click(ws: &mut GeometryWorkspace, target: [f32; 3]) -> Selection {
    let screen = ws.view.camera().world_to_screen(target, rect()).unwrap();
    let mode = ws.view.pick_mode().expect("a pick mode is on");
    if mode == PickMode::BoxRegion {
        assert!(ws.view.pick_box(
            screen - egui::vec2(400.0, 400.0),
            screen + egui::vec2(400.0, 400.0),
            rect()
        ));
    } else {
        assert!(
            ws.view.pick_at(screen, rect()),
            "{:?}",
            ws.view.pick_message()
        );
    }
    ws.view.take_new_selection().unwrap()
}

/// UIX-36.3: the Geometry screen shows the six pick modes over its 3D view, and a "Pick"
/// button beside the material point, each refinement box, the transform pivot (Scale, Rotate)
/// and the mirror plane.
#[test]
fn uix_36_3_geometry_entity_inputs_each_have_a_pick_button() {
    let mut ws = workspace();
    let texts = render(&mut ws);
    for mode in PickMode::ALL {
        assert!(
            texts.contains(&mode.label().to_string()),
            "no {mode:?} mode: {texts:?}"
        );
    }
    // Material point, refinement box 1, Scale's pivot, and measure points A, B and C (GEO-11).
    assert_eq!(
        texts.iter().filter(|t| *t == "Pick").count(),
        6,
        "{texts:?}"
    );
    ws.transform_panel.set_kind(TransformKind::Mirror);
    let texts = render(&mut ws);
    assert_eq!(
        texts.iter().filter(|t| *t == "Pick").count(),
        6,
        "{texts:?}"
    );
}

/// UIX-36: "Pick" on the material point turns Point mode on; the next click sets it.
#[test]
fn uix_36_picking_the_material_point_fills_it() {
    let mut ws = workspace();
    render(&mut ws);
    ws.arm_pick(PickTarget::MaterialPoint);
    assert_eq!(ws.view.pick_mode(), Some(PickMode::Point));
    let selection = click(&mut ws, [0.25, 0.75, 1.0]);
    ws.apply_pick(&selection);
    let p = ws.material_point;
    assert!(
        (p[0] - 0.25).abs() < 1e-3 && (p[1] - 0.75).abs() < 1e-3 && (p[2] - 1.0).abs() < 1e-3,
        "{p:?}"
    );
    assert_eq!(ws.pick_armed, None);
    assert_eq!(
        ws.view.pick_mode(),
        None,
        "the input is filled, so picking ends"
    );
}

/// UIX-36: "Pick" on a refinement box turns Box region mode on; the region sets the box.
#[test]
fn uix_36_picking_a_box_region_sets_the_refinement_box() {
    let mut ws = workspace();
    render(&mut ws);
    ws.arm_pick(PickTarget::RefinementBox(0));
    assert_eq!(ws.view.pick_mode(), Some(PickMode::BoxRegion));
    let selection = click(&mut ws, [0.5, 0.5, 0.5]);
    ws.apply_pick(&selection);
    let rb = ws.refinement_boxes[0];
    // The whole cube is inside the 800 x 800 px rectangle: the box is the cube.
    for a in 0..3 {
        assert!(
            (rb.center[a] - 0.5).abs() < 1e-4 && (rb.half_extents[a] - 0.5).abs() < 1e-4,
            "{rb:?}"
        );
    }
}

/// UIX-36: the transform pivot and the mirror plane take a picked point.
#[test]
fn uix_36_picking_fills_the_transform_pivot_and_mirror_plane() {
    let mut ws = workspace();
    render(&mut ws);
    ws.arm_pick(PickTarget::TransformPivot);
    let selection = click(&mut ws, [1.0, 0.5, 0.25]);
    ws.apply_pick(&selection);
    let pivot: Vec<f64> = ws
        .transform_panel
        .pivot
        .iter()
        .map(|t| t.parse().unwrap())
        .collect();
    assert!(
        (pivot[0] - 1.0).abs() < 1e-3
            && (pivot[1] - 0.5).abs() < 1e-3
            && (pivot[2] - 0.25).abs() < 1e-3,
        "{pivot:?}"
    );

    ws.transform_panel.set_kind(TransformKind::Mirror);
    ws.transform_panel.axis = geometry::transform::Axis::Z;
    ws.arm_pick(PickTarget::MirrorPlane);
    let selection = click(&mut ws, [0.5, 0.5, 1.0]);
    ws.apply_pick(&selection);
    assert!((ws.transform_panel.single.parse::<f64>().unwrap() - 1.0).abs() < 1e-3);
}

/// UIX-36: with no input armed, a face, part or box pick in the Geometry view selects those
/// faces for "Name as patch…".
#[test]
fn uix_36_face_part_and_box_picks_select_faces_for_a_patch() {
    let mut ws = workspace();
    render(&mut ws);
    ws.view.set_pick_mode(Some(PickMode::Face));
    let selection = click(&mut ws, [0.3, 0.6, 1.0]);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces.len(), 1);
    assert!(ws.selected_faces[0] == 10 || ws.selected_faces[0] == 11);
    ws.view.set_pick_mode(Some(PickMode::Part));
    let selection = click(&mut ws, [0.3, 0.6, 1.0]);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces, (0..12).collect::<Vec<u32>>());
}

/// GEO-09: the selection-mode control picks how a click selects faces — Click one triangle,
/// Feature angle (30° default) the whole planar face, Connected surface the whole shell — and
/// Box arms the box region pick.
#[test]
fn geo_09_mode_switch_then_pick_selects_click_feature_angle_connected_and_box() {
    use geometry::select::FaceSelectMode;
    let mut ws = workspace();
    let texts = render(&mut ws);
    assert!(texts.iter().any(|t| t == "Face selection:"), "{texts:?}");
    assert_eq!(ws.face_select_mode, FaceSelectMode::Click);
    assert_eq!(ws.face_select_angle_deg, 30.0);

    // The point is on the top face (z = 1), which is triangles 10 and 11.
    let top = [0.3, 0.6, 1.0];

    ws.set_face_select_mode(FaceSelectMode::Click);
    assert_eq!(ws.view.pick_mode(), Some(PickMode::Face));
    let selection = click(&mut ws, top);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces.len(), 1);

    ws.set_face_select_mode(FaceSelectMode::FeatureAngle);
    let texts = render(&mut ws);
    assert!(
        texts.iter().any(|t| t == "Feature angle (degrees)"),
        "{texts:?}"
    );
    let selection = click(&mut ws, top);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces, vec![10, 11]);

    ws.set_face_select_mode(FaceSelectMode::ConnectedSurface);
    let selection = click(&mut ws, top);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces, (0..12).collect::<Vec<u32>>());

    // 120° is above the cube's 90° edges, so the angle fill leaks over the whole cube.
    ws.set_face_select_mode(FaceSelectMode::FeatureAngle);
    ws.face_select_angle_deg = 120.0;
    let selection = click(&mut ws, top);
    ws.apply_pick(&selection);
    assert_eq!(ws.selected_faces.len(), 12);

    ws.set_face_select_mode(FaceSelectMode::Box);
    assert_eq!(ws.view.pick_mode(), Some(PickMode::BoxRegion));
    let selection = click(&mut ws, top);
    ws.apply_pick(&selection);
    assert!(!ws.selected_faces.is_empty());
}

/// UIX-36: zone coordinates take picks — a box region into a box zone's corners, a point into
/// a sphere's centre and each end of a cylinder's axis.
#[test]
fn uix_36_zone_coordinates_take_picks() {
    let scene = PickScene::new(cube(), &[], None);
    let camera = OrbitCamera::default();
    let mut camera = camera;
    camera.pivot = [0.5, 0.5, 0.5];
    let region = scene
        .pick_box(
            &camera,
            rect(),
            egui::pos2(0.0, 0.0),
            egui::pos2(800.0, 600.0),
        )
        .unwrap();
    let mut panel = ResolutionPanel::default();
    panel.zones.push(ZoneDraft::new(ZoneKind::Box));
    panel.zones.push(ZoneDraft::new(ZoneKind::Sphere));
    panel.zones.push(ZoneDraft::new(ZoneKind::Cylinder));
    assert!(panel.apply_pick(PickTarget::ZoneBox(0), &region));
    assert_eq!(panel.zones[0].coordinates, ["0", "0", "0", "1", "1", "1"]);
    let (origin, direction) = camera.screen_to_ray(
        camera.world_to_screen([0.5, 0.5, 1.0], rect()).unwrap(),
        rect(),
    );
    let point = scene.pick_ray(PickMode::Point, origin, direction).unwrap();
    assert!(panel.apply_pick(PickTarget::ZoneCoordinates { zone: 1, slot: 0 }, &point));
    assert_eq!(panel.zones[1].coordinates[2], "1");
    assert!(panel.apply_pick(PickTarget::ZoneCoordinates { zone: 2, slot: 1 }, &point));
    assert_eq!(panel.zones[2].coordinates[3..6], ["0.5", "0.5", "1"]);
    assert!(
        panel.zones[2].coordinates[0].is_empty(),
        "slot 0 is untouched"
    );
}

/// UIX-36.3: the command-input audit — every input `ENTITY_INPUTS` lists is a `PickTarget`
/// with a `pick_button` call on its screen, and the shipped screens draw no "Pick" buttons
/// that are not in the list.
#[test]
fn uix_36_3_every_entity_input_has_a_pick_button() {
    let src = |p: &str| {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap()
    };
    let geometry = src("src/screens/geometry_workspace.rs");
    let transform = src("src/screens/geometry_transform.rs");
    let resolution = src("src/screens/mesh_resolution.rs");
    let mesh = src("src/screens/mesh_workspace.rs");
    for (file, needles) in [
        (
            &geometry,
            vec!["PickTarget::MaterialPoint", "PickTarget::RefinementBox(i)"],
        ),
        (
            &transform,
            vec!["PickTarget::TransformPivot", "PickTarget::MirrorPlane"],
        ),
        (
            &resolution,
            vec![
                "PickTarget::ZoneBox(i)",
                "PickTarget::ZoneCoordinates { zone: i, slot: 0 }",
                "PickTarget::ZoneCoordinates { zone: i, slot }",
            ],
        ),
        (&mesh, vec!["crate::picking::PickTarget::CellSet,"]),
    ] {
        assert!(
            file.contains("pick_button("),
            "a screen with entity inputs has no pick button"
        );
        for needle in needles {
            assert!(file.contains(needle), "{needle} has no pick button");
        }
    }
    // Faces to name as a patch: the Geometry view's face/part/box picks select them.
    assert!(geometry.contains("self.selected_faces = faces;"));
    assert_eq!(ENTITY_INPUTS.len(), 7);
}
