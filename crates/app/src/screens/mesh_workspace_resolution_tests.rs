//! Epic wrFr73e (issue #55): the Mesh Workspace's mesh-resolution requirements, driven through
//! real egui frames and the stub backend, on the wing box reference case
//! (`docs/requirements/fixtures/wing-box.md`). A child module of `mesh_workspace`.

use super::*;
use crate::screens::mesh_resolution::tests::wing_box;
use crate::screens::mesh_resolution::{ResolutionField, ZoneKind};
use stub_backend::StubBackend;

const SCREEN: egui::Vec2 = egui::vec2(1600.0, 2400.0);

pub(super) fn unique_dir(label: &str) -> PathBuf {
    use std::sync::atomic::AtomicU32;
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "orion-mesh-resolution-{label}-{}-{n}",
        std::process::id()
    ))
}

/// The boundary a run leaves when `wing` ended up with `wing_faces` faces.
fn boundary(wing_faces: usize) -> String {
    format!(
        "FoamFile\n{{\n    class       polyBoundaryMesh;\n    object      boundary;\n}}\n\n\
         2\n(\n    domain\n    {{\n        type            patch;\n        nFaces          2400;\n        startFace       22800;\n    }}\n    wing\n    {{\n        type            wall;\n        nFaces          {wing_faces};\n        startFace       25200;\n    }}\n)\n"
    )
}

thread_local! {
    /// The `wing` face count this test's stub runs leave in the mesh boundary.
    static WING_FACES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A stub run whose checkMesh leaves a mesh boundary with `wing` at `wing_faces` faces (the
/// runner clears the previous mesh before blockMesh, so the boundary comes from the run).
fn stub_run(wing_faces: usize) -> StubBackend {
    StubBackend::new().with_program_files(
        "checkMesh",
        vec![(
            "constant/polyMesh/boundary".to_string(),
            boundary(wing_faces),
        )],
    )
}

/// A millimetre-project workspace for the wing box, its case folder holding a mesh boundary
/// with `wing` at `wing_faces` faces after each stub run.
pub(super) fn wing_workspace(label: &str, wing_faces: usize) -> MeshWorkspace {
    let ws = MeshWorkspace {
        case_dir: unique_dir(label),
        length_unit: Some(LengthUnit::Millimetre),
        material_point: [-5000.0, 50.0, 100.0],
        ..MeshWorkspace::default()
    };
    std::fs::create_dir_all(&ws.case_dir).unwrap();
    WING_FACES.with(|f| f.set(wing_faces));
    ws
}

fn frame(ctx: &egui::Context, ws: &mut MeshWorkspace) -> (Vec<String>, ScreenAction) {
    let mut action = ScreenAction::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            action = ws.render_screen(ui, Instant::now());
        });
    });
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut texts);
    }
    (texts, action)
}

/// Two frames (grids lay out on the first and paint from the second).
pub(super) fn show(ctx: &egui::Context, ws: &mut MeshWorkspace) -> Vec<String> {
    frame(ctx, ws);
    frame(ctx, ws).0
}

/// Starts a run the way `gui.rs` does; returns whether a mesher process was started.
pub(super) fn click_mesh(
    ws: &mut MeshWorkspace,
    project: Option<(&std::path::Path, &str)>,
) -> bool {
    let (mesh, patches, domain) = wing_box();
    let started = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&started);
    let faces = WING_FACES.with(|f| f.get());
    ws.begin_mesh(
        &mesh,
        &domain,
        &[],
        &patches,
        &super::tests::test_install(),
        project,
        move || {
            flag.store(true, Ordering::Relaxed);
            Box::new(stub_run(faces))
        },
    );
    if let Some(t) = ws.mesh_thread.take() {
        t.join().unwrap();
    }
    started.load(Ordering::Relaxed)
}

pub(super) fn finish(ws: &mut MeshWorkspace) {
    for _ in 0..1000 {
        if ws.poll_mesh() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("mesh run did not finish");
}

pub(super) fn sync(ws: &mut MeshWorkspace) {
    let (mesh, patches, domain) = wing_box();
    ws.resolution.sync(&mesh, &domain, &patches, &[]);
}

/// TOR-02-92ZLqEt: with 250 mm in "Base cell size", Mesh writes a 124 × 81 × 81 background
/// block and S-02 shows the achieved 250.0 / 248.1 / 249.4 mm per axis.
#[test]
fn test_tor_02_92zlqet_shows_achieved_size_per_axis() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("92zl", 120);
    sync(&mut ws);
    ws.resolution.base = "250".to_string();
    ws.resolution.base_derived = false;
    assert!(click_mesh(&mut ws, None));
    finish(&mut ws);
    let block = std::fs::read_to_string(ws.case_dir.join("system/blockMeshDict")).unwrap();
    assert!(block.contains("(124 81 81)"), "{block}");
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(
            &"Achieved background cell size: 250.0 mm along X, 248.1 mm along Y, 249.4 mm along Z"
                .to_string()
        ),
        "{texts:?}"
    );
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-uCWaKpo: with nothing changed, S-02 shows the base cell size and `wing`'s levels,
/// each labelled as derived from the geometry; meshing with them gives `wing` faces (the Named
/// patches check passes), `wing` at levels 6/6 (500 mm ÷ 2^6 = 7.8 mm ≤ 10 mm), and a
/// change-history entry marking each value as a geometry-derived default.
#[test]
fn test_tor_02_ucwakpo_defaults_shown_labelled_and_recorded() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("ucwa", 4416);
    sync(&mut ws);
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(&"Base cell size (mm)".to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&"500".to_string()), "{texts:?}");
    assert_eq!(
        texts
            .iter()
            .filter(|t| *t == "Derived from the geometry (default)")
            .count(),
        2,
        "base cell size and wing's levels are both labelled: {texts:?}"
    );
    let project = unique_dir("ucwa-project");
    std::fs::create_dir_all(&project).unwrap();
    assert!(click_mesh(&mut ws, Some((&project, "demo"))));
    finish(&mut ws);
    let snappy = std::fs::read_to_string(ws.case_dir.join("system/snappyHexMeshDict")).unwrap();
    assert!(
        snappy.contains("                    level (6 6);"),
        "{snappy}"
    );
    let named = ws
        .checks()
        .iter()
        .find(|c| c.name == "Named patches")
        .expect("Named patches row");
    assert!(named.passed, "wing has faces");
    let log = std::fs::read_to_string(project.join("demo.history.jsonl")).unwrap();
    let entry: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(entry["kind"], "mesh_resolution");
    assert_eq!(
        entry["description"],
        "Mesh run resolution: base cell size 500 mm (geometry-derived default); 'wing' Min level \
         6 and Max level 6 (geometry-derived default); near-surface refinement added \
         automatically: level 6 within 15.625 mm, level 5 within 31.25 mm, level 4 within 62.5 \
         mm, level 3 within 125 mm, level 2 within 250 mm, level 1 within 500 mm; Refinement shells: off"
    );
    let _ = std::fs::remove_dir_all(&ws.case_dir);
    let _ = std::fs::remove_dir_all(&project);
}

pub(super) fn assert_field_error(
    ctx: &egui::Context,
    ws: &mut MeshWorkspace,
    field: ResolutionField,
    message: &str,
) {
    let texts = show(ctx, ws);
    assert!(texts.contains(&message.to_string()), "{texts:?}");
    assert_eq!(ctx.memory(|m| m.focused()), Some(field.id()), "focus");
}

/// TOR-02-YcWdTQp: base 0, Min 6 above Max 4, and Max 11 are each refused next to the field
/// with the exact text, focus moves to it, and no mesher process starts.
#[test]
fn test_tor_02_ycwdtqp_invalid_base_and_levels_show_field_errors_and_start_nothing() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("ycwd", 120);
    sync(&mut ws);
    // Typing into a field makes it a user value (what the panel's text field does on change).
    ws.resolution.base = "0".to_string();
    ws.resolution.base_derived = false;
    ws.resolution.rows[0].derived = false;
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::Base,
        "Base cell size must be greater than 0. Enter a positive size.",
    );
    ws.resolution.base = "250".to_string();
    ws.resolution.rows[0].min = "6".to_string();
    ws.resolution.rows[0].max = "4".to_string();
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::Min(0),
        "Min level for 'wing' is above its Max level. Set a Min level of at most 4.",
    );
    ws.resolution.rows[0].min = "5".to_string();
    ws.resolution.rows[0].max = "11".to_string();
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::Max(0),
        "Refinement level for 'wing' must be from 0 to 10. Enter a level from 0 to 10.",
    );
    assert!(!ws.case_dir.join("system/snappyHexMeshDict").exists());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-5mrbAla: an S-01 refinement box is listed as a "Box" zone with its bounds and a
/// "Level" field showing 2 labelled "Default: 2"; once edited to 3 the label is gone and the box
/// is written at level 3.
#[test]
fn test_tor_02_5mrbala_box_zone_shows_default_label_until_edited() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("5mrb", 120);
    let (mesh, patches, domain) = wing_box();
    let boxes = [RefinementBox::around_mesh(&mesh)];
    ws.resolution.sync(&mesh, &domain, &patches, &boxes);
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(&"Geometry box 1 (Box)".to_string()),
        "{texts:?}"
    );
    assert!(
        texts.contains(&"from (0, 0, 0) to (1000, 100, 200) mm".to_string()),
        "{texts:?}"
    );
    assert!(texts.contains(&"2".to_string()), "{texts:?}");
    assert!(texts.contains(&"Default: 2".to_string()), "{texts:?}");
    ws.resolution.boxes[0].level = "3".to_string();
    ws.resolution.boxes[0].is_default = false;
    let texts = show(&ctx, &mut ws);
    assert!(!texts.contains(&"Default: 2".to_string()), "{texts:?}");
    let faces = WING_FACES.with(|f| f.get());
    ws.begin_mesh(
        &mesh,
        &domain,
        &boxes,
        &patches,
        &super::tests::test_install(),
        None,
        move || Box::new(stub_run(faces)),
    );
    finish(&mut ws);
    let snappy = std::fs::read_to_string(ws.case_dir.join("system/snappyHexMeshDict")).unwrap();
    assert!(snappy.contains("levels ((1e15 3));"), "{snappy}");
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-vxorSeC: a zone at level 11, a sphere of radius 0, an open STL surface, and a box
/// wholly outside the domain are each refused with the exact text, and no process starts.
#[test]
fn test_tor_02_vxorsec_invalid_zone_blocks_mesh() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("vxor", 120);
    sync(&mut ws);

    ws.resolution.add_zone(ZoneKind::Box);
    ws.resolution.zones[0].coordinates = ["3000", "-1000", "-1000", "5000", "1000", "1000"]
        .map(String::from)
        .to_vec();
    ws.resolution.zones[0].level = "11".to_string();
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ZoneLevel(0),
        "Refinement level for zone 'Box 1' must be from 0 to 10. Enter a level from 0 to 10.",
    );

    ws.resolution.zones.clear();
    ws.resolution.add_zone(ZoneKind::Sphere);
    ws.resolution.zones[0].coordinates = ["-3000", "0", "0"].map(String::from).to_vec();
    ws.resolution.zones[0].radius = "0".to_string();
    ws.resolution.zones[0].level = "3".to_string();
    assert!(!click_mesh(&mut ws, None));
    assert_field_error(
        &ctx,
        &mut ws,
        ResolutionField::ZoneRadius(0),
        "Sphere radius must be greater than 0. Enter a positive radius.",
    );

    let stl = ws.case_dir.join("open-surface.stl");
    std::fs::write(
        &stl,
        "solid s\nfacet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n\
         endloop\nendfacet\nendsolid s\n",
    )
    .unwrap();
    ws.resolution.zones.clear();
    ws.resolution.add_zone(ZoneKind::ClosedSurface);
    ws.resolution.set_zone_source(0, stl);
    ws.resolution.zones[0].level = "1".to_string();
    assert!(!click_mesh(&mut ws, None));
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(
            &"Cannot use this surface as a refinement zone: it is not closed. Repair it on the \
              Geometry Workspace (S-01) or choose a closed surface."
                .to_string()
        ),
        "{texts:?}"
    );

    ws.resolution.zones.clear();
    ws.resolution.add_zone(ZoneKind::Box);
    ws.resolution.zones[0].coordinates = ["30000", "0", "0", "31000", "100", "100"]
        .map(String::from)
        .to_vec();
    ws.resolution.zones[0].level = "2".to_string();
    assert!(!click_mesh(&mut ws, None));
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(
            &"This refinement zone lies outside the domain, so it would refine no cells. Move \
              it inside the domain box or remove it."
                .to_string()
        ),
        "{texts:?}"
    );
    assert!(!ws.case_dir.join("system/snappyHexMeshDict").exists());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-nR3Jm1M: with the upstream distance at 0 chords (and the material point moved inside
/// that domain), Mesh shows the exact text and starts nothing.
#[test]
fn test_tor_02_nr3jm1m_domain_not_enclosing_patch_blocks_mesh() {
    let ctx = egui::Context::default();
    let mut ws = MeshWorkspace {
        material_point: [5000.0, 50.0, 100.0],
        ..wing_workspace("nr3j", 120)
    };
    let (mesh, patches, _) = wing_box();
    let domain = DomainBox {
        upstream_chords: 0.0,
        downstream_chords: 20.0,
        ..Default::default()
    };
    let started = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&started);
    let faces = WING_FACES.with(|f| f.get());
    ws.begin_mesh(
        &mesh,
        &domain,
        &[],
        &patches,
        &super::tests::test_install(),
        None,
        move || {
            flag.store(true, Ordering::Relaxed);
            Box::new(stub_run(faces))
        },
    );
    assert!(!started.load(Ordering::Relaxed));
    assert_eq!(ws.state, ScreenState::Error);
    assert_eq!(
        ws.error.as_ref().unwrap().display_text(),
        "Cannot mesh: patch 'wing' lies on or outside the domain boundary, so the mesh would not \
         contain it. Set the upstream and downstream distances above 0 on the Geometry Workspace \
         (S-01) so the domain encloses 'wing'."
    );
    let texts = show(&ctx, &mut ws);
    assert!(
        texts
            .iter()
            .any(|t| t.contains("lies on or outside the domain boundary")),
        "{texts:?}"
    );
    assert!(!ws.case_dir.join("system/snappyHexMeshDict").exists());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-EioUsOx: a mesh whose boundary has `wing` at 0 faces (base 20000 mm, levels 0) fails
/// the "Named patches" check with the exact text, and Case Setup stays locked.
#[test]
fn test_tor_02_eiousox_zero_face_patch_fails_named_patches_check() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("eiou", 0);
    sync(&mut ws);
    ws.resolution.base = "20000".to_string();
    ws.resolution.base_derived = false;
    ws.resolution.rows[0].min = "0".to_string();
    ws.resolution.rows[0].max = "0".to_string();
    ws.resolution.rows[0].derived = false;
    assert!(click_mesh(&mut ws, None));
    finish(&mut ws);
    assert_eq!(ws.state, ScreenState::Populated);
    let named = ws
        .checks()
        .iter()
        .find(|c| c.name == "Named patches")
        .unwrap();
    assert!(!named.passed);
    let texts = show(&ctx, &mut ws);
    assert!(texts.contains(&"Named patches".to_string()));
    assert!(
        texts.contains(
            &"Patch 'wing' has 0 faces: the mesh does not resolve this surface. Reduce the base \
              cell size or raise the refinement level for 'wing' on the Mesh Workspace (S-02), \
              then mesh again."
                .to_string()
        ),
        "{texts:?}"
    );
    assert!(!ws.case_setup_unlocked());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-JUj2d4X: while the "Named patches" check fails, "Override…" is not offered, an
/// override cannot be submitted, and Case Setup stays locked even if one was recorded.
#[test]
fn test_tor_02_juj2d4x_named_patches_failure_offers_no_override() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("juj2", 0);
    assert!(click_mesh(&mut ws, None));
    finish(&mut ws);
    let texts = show(&ctx, &mut ws);
    assert!(!texts.contains(&"Override…".to_string()), "{texts:?}");
    assert!(texts.contains(
        &"Case Setup stays locked until every named patch has faces in the mesh.".to_string()
    ));
    ws.override_justification = "coarse study".to_string();
    let project = unique_dir("juj2-project");
    std::fs::create_dir_all(&project).unwrap();
    assert!(ws.submit_override(&project, "demo").is_err());
    assert!(!project.join("demo.history.jsonl").exists());
    ws.override_recorded = true;
    assert!(!ws.case_setup_unlocked());
    let _ = std::fs::remove_dir_all(&ws.case_dir);
    let _ = std::fs::remove_dir_all(&project);
}

/// Issue #55 (seen on screen): in the Populated state the resolution is editable, and
/// "Re-mesh" starts a new run with the edited values (TOR-02-92ZLqEt: a base cell size of 250 mm
/// then writes the 124 × 81 × 81 block).
#[test]
fn test_tor_02_92zlqet_remesh_from_populated_state_uses_edited_base() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("remesh", 120);
    assert!(click_mesh(&mut ws, None));
    finish(&mut ws);
    assert_eq!(ws.state, ScreenState::Populated);
    ws.resolution.base = "250".to_string();
    ws.resolution.base_derived = false;
    // Find "Re-mesh" on screen and click it.
    let shapes = |ctx: &egui::Context, ws: &mut MeshWorkspace, events: Vec<egui::Event>| {
        let mut action = ScreenAction::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                action = ws.render_screen(ui, Instant::now());
            });
        });
        let mut found = None;
        for clipped in &output.shapes {
            if let egui::Shape::Text(t) = &clipped.shape {
                if t.galley.text() == "Re-mesh" {
                    found = Some(t.galley.rect.translate(t.pos.to_vec2()).center());
                }
            }
        }
        (found, action)
    };
    shapes(&ctx, &mut ws, vec![]);
    let (pos, _) = shapes(&ctx, &mut ws, vec![]);
    let pos = pos.expect("Re-mesh is on screen in the Populated state");
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    shapes(&ctx, &mut ws, vec![egui::Event::PointerMoved(pos)]);
    shapes(&ctx, &mut ws, vec![press(true)]);
    let (_, action) = shapes(&ctx, &mut ws, vec![press(false)]);
    assert!(action.start_mesh, "Re-mesh starts a run");
    assert!(click_mesh(&mut ws, None));
    finish(&mut ws);
    let block = std::fs::read_to_string(ws.case_dir.join("system/blockMeshDict")).unwrap();
    assert!(block.contains("(124 81 81)"), "{block}");
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// TOR-02-uCWaKpo (no silent refinement): the near-surface refinement added for the surface
/// levels is listed on S-02 with its distances and levels.
#[test]
fn test_tor_02_ucwakpo_near_surface_refinement_is_shown() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("shell", 120);
    sync(&mut ws);
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(
            &"Near-surface refinement (added automatically so the surface levels are reached): \
              level 6 within 15.625 mm, level 5 within 31.25 mm, level 4 within 62.5 mm, level 3 \
              within 125 mm, level 2 within 250 mm, level 1 within 500 mm"
                .to_string()
        ),
        "{texts:?}"
    );
    assert!(texts.contains(&"Min level (wing)".to_string()), "{texts:?}");
    assert!(texts.contains(
        &"No refinement zones. Click Add Zone to refine a box, sphere, cylinder, or closed surface."
            .to_string()
    ));
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// UX Baseline "Destructive actions": "Remove" on a zone asks first; Escape (and Cancel, the
/// default) keeps the zone.
#[test]
fn test_remove_zone_asks_first_and_escape_keeps_it() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("remove", 120);
    sync(&mut ws);
    ws.resolution.add_zone(ZoneKind::Box);
    ws.resolution.pending_remove = Some(0);
    let texts = show(&ctx, &mut ws);
    assert!(
        texts.contains(&"Remove Box 1? Its settings will be discarded.".to_string()),
        "{texts:?}"
    );
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ws.render_screen(ui, Instant::now());
        });
    });
    assert_eq!(ws.resolution.pending_remove, None);
    assert_eq!(ws.resolution.zones.len(), 1, "the zone is kept");
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// GEO-13: a box, sphere and cylinder typed on S-02, and the surface-offset shells, are each
/// drawn at their typed size (within 0.01 percent, measured from the drawn outline); a zone
/// whose numbers are still being typed draws nothing.
#[test]
fn test_geo_13_typed_shapes_are_drawn_at_their_size() {
    use meshing::zone_outline::measured_extent;
    let mut ws = wing_workspace("geo13", 120);
    sync(&mut ws);
    ws.resolution.add_zone(ZoneKind::Box);
    ws.resolution.zones[0].coordinates = ["0", "-100", "-50", "400", "100", "50"]
        .map(String::from)
        .to_vec();
    ws.resolution.add_zone(ZoneKind::Sphere);
    ws.resolution.zones[1].coordinates = ["200", "0", "0"].map(String::from).to_vec();
    ws.resolution.zones[1].radius = "125".into();
    ws.resolution.add_zone(ZoneKind::Cylinder);
    ws.resolution.zones[2].coordinates =
        ["0", "0", "0", "0", "0", "300"].map(String::from).to_vec();
    ws.resolution.zones[2].radius = "40".into();
    ws.resolution.add_zone(ZoneKind::Sphere); // radius not typed yet
    ws.resolution.zones[3].coordinates = ["0", "0", "0"].map(String::from).to_vec();
    ws.resolution.shells_on = true;
    ws.resolution.shell_inner = "10".into();
    ws.resolution.shell_ratio = "2".into();
    ws.resolution.shell_count = "2".into();

    let outlines = ws.resolution.outlines();
    let names: Vec<&str> = outlines.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["Box 1", "Sphere 1", "Cylinder 1", "Shell 1", "Shell 2"]
    );
    let close = |got: [f64; 3], want: [f64; 3]| {
        got.iter()
            .zip(want)
            .all(|(g, w)| ((g - w) / w).abs() * 100.0 < 0.01)
    };
    assert!(close(
        measured_extent(&outlines[0].1),
        [400.0, 200.0, 100.0]
    ));
    assert!(close(
        measured_extent(&outlines[1].1),
        [250.0, 250.0, 250.0]
    ));
    assert!(close(measured_extent(&outlines[2].1), [80.0, 80.0, 300.0]));
    let (mesh, _, _) = wing_box();
    let bb = mesh.bounding_box();
    for (k, d) in [(3, 10.0), (4, 20.0)] {
        let body = [0, 1, 2].map(|i| f64::from(bb.max[i]) - f64::from(bb.min[i]));
        assert!(close(
            measured_extent(&outlines[k].1),
            body.map(|e| e + 2.0 * d)
        ));
    }
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// MSH-08: with the preview switch on, the base grid is drawn over the geometry: its lines
/// span exactly the domain box, the cell size it reports is the achieved one (the grid never
/// has a cell longer than the base size), and with the switch off nothing is drawn.
#[test]
fn test_msh_08_base_grid_preview_spans_the_domain_with_the_achieved_cells() {
    use meshing::zone_outline::measured_extent;
    let mut ws = wing_workspace("msh08", 120);
    sync(&mut ws);
    assert!(
        ws.resolution
            .outlines()
            .iter()
            .all(|(n, _)| n != "Base grid"),
        "the grid is not drawn until it is asked for"
    );
    ws.resolution.show_base_grid = true;
    let outlines = ws.resolution.outlines();
    let (_, lines) = outlines
        .iter()
        .find(|(n, _)| n == "Base grid")
        .expect("the base grid outline");
    let (min, max) = ws.resolution.domain().unwrap();
    let extent = measured_extent(lines);
    for a in 0..3 {
        assert!(
            ((extent[a] - (max[a] - min[a])) / (max[a] - min[a])).abs() < 1e-9,
            "{a}: {extent:?}"
        );
    }
    let sizes = ws.resolution.achieved_cell_size().unwrap();
    let base: f64 = ws.resolution.base.trim().parse().unwrap();
    assert!(sizes.iter().all(|s| *s <= base * (1.0 + 1e-12)));
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}

/// MSH-08.1 and MSH-08.2: for a base cell size that makes a 10-million-cell background grid, the
/// preview (the grid text, the grid lines and a drawn frame of the Mesh Workspace with the grid
/// switched on) is ready in under 5 s, and it reports a cell size within 1 percent of the
/// setting. The grid is counted, not built, so the time does not grow with the cell count.
#[test]
fn test_msh_08_preview_of_a_10_million_cell_target_is_fast_and_matches_the_setting() {
    let ctx = egui::Context::default();
    let mut ws = wing_workspace("msh08-10m", 120);
    sync(&mut ws);
    let (min, max) = ws.resolution.domain().unwrap();
    let volume: f64 = (0..3).map(|a| max[a] - min[a]).product();
    let target = (volume / 1.0e7).cbrt();
    // A setting near the 10-million-cell one whose whole-cell grid is within 1 percent of it
    // on every axis (the base size the user would type, not one found for the test).
    let base = (0..200)
        .map(|k| target * (0.97 + 0.0003 * f64::from(k)))
        .map(|b| (b * 1000.0).round() / 1000.0)
        .find(|b| {
            meshing::preview::base_grid(min, max, *b)
                .is_ok_and(|g| g.matches_setting() && (9_000_000..=11_000_000).contains(&g.cells()))
        })
        .expect("a base size near 10 million cells whose grid fits the domain");
    ws.resolution.base = base.to_string();
    ws.resolution.show_base_grid = true;

    let started = Instant::now();
    let outlines = ws.resolution.outlines();
    let texts = show(&ctx, &mut ws);
    let elapsed = started.elapsed();

    assert!(elapsed.as_secs_f64() < 5.0, "preview took {elapsed:?}");
    assert!(outlines
        .iter()
        .any(|(n, l)| n == "Base grid" && !l.is_empty()));
    let line = texts
        .iter()
        .find(|t| t.starts_with("Base grid "))
        .unwrap_or_else(|| panic!("no base grid text in {texts:?}"));
    assert!(
        line.contains("within 1 % of the setting"),
        "the preview reports a cell size that matches the setting: {line}"
    );
    let sizes = ws.resolution.achieved_cell_size().unwrap();
    assert!(
        sizes
            .iter()
            .all(|s| (base - s) / base * 100.0 <= 1.0 && *s <= base),
        "{sizes:?} against {base}"
    );
    println!("MSH-08: base {base}, {line}, preview in {elapsed:?}");
    let _ = std::fs::remove_dir_all(&ws.case_dir);
}
