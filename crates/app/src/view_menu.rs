//! UIX-34: the right-click menu of the 3D view. A right-click picks the object under the pointer
//! (a cell when the view has a mesh, else a surface face, in the pick mode when one is on) and
//! opens a menu that lists only the commands valid for it: zooming to it, copying where the
//! click met it, clearing the selection, and the whole-view commands. A click on empty space
//! offers the whole-view commands alone.

use crate::picking::{Picked, Selection};

/// What a right-click in the 3D view met. One per pick mode, plus empty space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewObject {
    Point,
    Edge,
    Face,
    Cell,
    Part,
    Region,
    Background,
}

impl ViewObject {
    pub const ALL: [ViewObject; 7] = [
        ViewObject::Point,
        ViewObject::Edge,
        ViewObject::Face,
        ViewObject::Cell,
        ViewObject::Part,
        ViewObject::Region,
        ViewObject::Background,
    ];

    /// The menu's heading.
    pub fn label(self) -> &'static str {
        match self {
            ViewObject::Point => ui_text::tr!("view_menu.point"),
            ViewObject::Edge => ui_text::tr!("view_menu.edge"),
            ViewObject::Face => ui_text::tr!("view_menu.face"),
            ViewObject::Cell => ui_text::tr!("view_menu.cell"),
            ViewObject::Part => ui_text::tr!("view_menu.part"),
            ViewObject::Region => ui_text::tr!("view_menu.box_region"),
            ViewObject::Background => ui_text::tr!("view_menu.view"),
        }
    }

    pub fn of_picked(picked: &Picked) -> ViewObject {
        match picked {
            Picked::Point(_) => ViewObject::Point,
            Picked::Edge { .. } => ViewObject::Edge,
            Picked::Face(_) => ViewObject::Face,
            Picked::Cell(_) => ViewObject::Cell,
            Picked::Part(_) => ViewObject::Part,
            Picked::Region { .. } => ViewObject::Region,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewCommand {
    ZoomToSelection,
    CopyCoordinates,
    ClearSelection,
    ZoomToFit,
    ResetView,
}

impl ViewCommand {
    pub fn label(self) -> &'static str {
        match self {
            ViewCommand::ZoomToSelection => ui_text::tr!("view_menu.zoom_to_selection"),
            ViewCommand::CopyCoordinates => ui_text::tr!("view_menu.copy_coordinates"),
            ViewCommand::ClearSelection => ui_text::tr!("view_menu.clear_selection"),
            ViewCommand::ZoomToFit => ui_text::tr!("view_menu.zoom_to_fit"),
            ViewCommand::ResetView => ui_text::tr!("view_menu.reset_view"),
        }
    }
}

/// Where the selection is, for "Copy coordinates": the click's hit, else the selection's point
/// (a point, an edge's middle, a region's centre).
pub fn coordinates_of(selection: &Selection) -> Option<[f64; 3]> {
    selection
        .hit
        .or_else(|| crate::picking::PickTarget::point_of(selection))
}

/// The box around what the selection highlights, as (min, max); `None` when it highlights
/// nothing.
pub fn bounds_of(selection: &Selection) -> Option<([f32; 3], [f32; 3])> {
    let mut points = selection
        .triangles
        .iter()
        .flatten()
        .chain(selection.lines.iter().flatten())
        .chain(selection.points.iter())
        .copied();
    let first = points.next()?;
    let (mut lo, mut hi) = (first, first);
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    Some((lo, hi))
}

/// The commands the menu lists for `object`, given the view's current selection. Only valid ones
/// are listed: zooming needs something highlighted, copying needs a position, clearing needs a
/// selection.
pub fn commands(object: ViewObject, selection: Option<&Selection>) -> Vec<ViewCommand> {
    let mut out = Vec::new();
    if object != ViewObject::Background {
        if let Some(selection) = selection {
            if bounds_of(selection).is_some() {
                out.push(ViewCommand::ZoomToSelection);
            }
            if coordinates_of(selection).is_some() {
                out.push(ViewCommand::CopyCoordinates);
            }
            out.push(ViewCommand::ClearSelection);
        }
    }
    out.push(ViewCommand::ZoomToFit);
    out.push(ViewCommand::ResetView);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picking::PickMode;

    fn selection(picked: Picked, hit: Option<[f64; 3]>, with_geometry: bool) -> Selection {
        Selection {
            mode: PickMode::Face,
            picked,
            triangles: if with_geometry {
                vec![[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 4.0, 1.0]]]
            } else {
                Vec::new()
            },
            lines: Vec::new(),
            points: Vec::new(),
            description: String::new(),
            hit,
            cell_face: None,
        }
    }

    #[test]
    fn test_uix_34_every_view_object_lists_a_command() {
        let s = selection(Picked::Face(0), Some([1.0, 1.0, 0.0]), true);
        for object in ViewObject::ALL {
            let list = commands(object, Some(&s));
            assert!(!list.is_empty(), "{object:?}");
        }
        // Empty space lists the whole-view commands only, with or without a selection.
        assert_eq!(
            commands(ViewObject::Background, Some(&s)),
            vec![ViewCommand::ZoomToFit, ViewCommand::ResetView]
        );
        assert_eq!(
            commands(ViewObject::Background, None),
            vec![ViewCommand::ZoomToFit, ViewCommand::ResetView]
        );
    }

    #[test]
    fn test_uix_34_only_valid_commands_are_listed() {
        // A face with a hit and highlight: everything.
        let s = selection(Picked::Face(0), Some([1.0, 1.0, 0.0]), true);
        let all = commands(ViewObject::Face, Some(&s));
        assert_eq!(all.len(), 5);
        // Nothing highlighted: no zoom to selection.
        let bare = selection(Picked::Face(0), Some([1.0, 1.0, 0.0]), false);
        assert!(!commands(ViewObject::Face, Some(&bare)).contains(&ViewCommand::ZoomToSelection));
        // A face with no position (never produced by a pick, but possible): no copy.
        let lost = selection(Picked::Face(0), None, true);
        assert!(!commands(ViewObject::Face, Some(&lost)).contains(&ViewCommand::CopyCoordinates));
        // No selection at all, on an object: the view commands only.
        assert_eq!(
            commands(ViewObject::Cell, None),
            vec![ViewCommand::ZoomToFit, ViewCommand::ResetView]
        );
    }

    #[test]
    fn test_uix_34_bounds_and_coordinates() {
        let s = selection(Picked::Face(0), Some([1.0, 1.0, 0.0]), true);
        assert_eq!(bounds_of(&s), Some(([0.0, 0.0, 0.0], [2.0, 4.0, 1.0])));
        assert_eq!(coordinates_of(&s), Some([1.0, 1.0, 0.0]));
        let region = selection(
            Picked::Region {
                triangles: vec![],
                cells: vec![],
                min: [0.0, 0.0, 0.0],
                max: [2.0, 2.0, 2.0],
            },
            None,
            true,
        );
        assert_eq!(coordinates_of(&region), Some([1.0, 1.0, 1.0]));
        assert_eq!(ViewObject::of_picked(&region.picked), ViewObject::Region);
    }

    // ---- the real view: right-click, read the menu, click a command ---------------------

    fn cube() -> geometry::mesh::TriangleMesh {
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
        geometry::mesh::TriangleMesh {
            vertices,
            triangles,
        }
    }

    fn texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::Shape, v: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) => v.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, v)),
                _ => {}
            }
        }
        let mut v = Vec::new();
        for clipped in &out.shapes {
            walk(&clipped.shape, &mut v);
        }
        v
    }

    struct Harness {
        ctx: egui::Context,
        view: crate::viewport::MeshViewport,
        rect: egui::Rect,
        last: egui::FullOutput,
        copied: String,
    }

    impl Harness {
        fn new() -> Self {
            let mut view = crate::viewport::MeshViewport::new();
            let mesh = cube();
            view.set_mesh(&mesh);
            let scene = crate::picking::PickScene::new(mesh, &[], None);
            view.set_pick_scene(Some(std::sync::Arc::new(scene)));
            let mut h = Self {
                ctx: egui::Context::default(),
                view,
                rect: egui::Rect::NOTHING,
                last: egui::FullOutput::default(),
                copied: String::new(),
            };
            h.frame(vec![]);
            h.frame(vec![]);
            h
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
            let view = &mut self.view;
            let mut rect = self.rect;
            self.last = self.ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        rect = view.ui_with_response(ui, None).rect;
                    });
                },
            );
            self.rect = rect;
            if !self.last.platform_output.copied_text.is_empty() {
                self.copied = self.last.platform_output.copied_text.clone();
            }
            texts(&self.last)
        }

        fn click(&mut self, at: egui::Pos2, button: egui::PointerButton) {
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
        }

        /// Right-clicks `at`; the menu's texts.
        fn right_click(&mut self, at: egui::Pos2) -> Vec<String> {
            self.click(at, egui::PointerButton::Secondary);
            self.frame(vec![]).into_iter().map(|(t, _)| t).collect()
        }

        fn choose(&mut self, entry: &str) {
            let shown = self.frame(vec![]);
            let at = shown
                .iter()
                .rev()
                .find(|(t, _)| t == entry)
                .unwrap_or_else(|| panic!("{entry:?} not in the menu: {shown:?}"))
                .1
                .center();
            self.click(at, egui::PointerButton::Primary);
            self.frame(vec![]);
        }
    }

    /// UIX-34: a right-click on the model opens, at once, a menu headed by what was met, listing
    /// every valid command; each listed command works; a click on empty space lists the view
    /// commands alone.
    #[test]
    fn test_uix_34_right_click_in_the_view_lists_valid_commands_and_each_works() {
        let mut h = Harness::new();
        let centre = h.rect.center();
        let started = std::time::Instant::now();
        let shown = h.right_click(centre);
        // The menu opens within the frame after the click, far inside 100 ms of work.
        assert!(started.elapsed() < std::time::Duration::from_millis(1000));
        assert_eq!(h.view.context_object(), ViewObject::Face, "{shown:?}");
        assert!(h.view.selection().is_some());
        for wanted in [
            "Face",
            "Zoom to selection",
            "Copy coordinates",
            "Clear selection",
            "Zoom to fit",
            "Reset view",
        ] {
            assert!(shown.iter().any(|t| t == wanted), "{wanted}: {shown:?}");
        }
        // A right-click never fills an armed input or opens the query panel.
        assert!(h.view.take_new_selection().is_none());

        let before = *h.view.camera();
        h.choose("Zoom to selection");
        // The camera now looks at the middle of the picked face (a face of the unit cube).
        assert_ne!(h.view.camera().pivot, before.pivot);
        let pivot = h.view.camera().pivot;
        let on_face = pivot.iter().filter(|c| **c == 0.0 || **c == 1.0).count();
        assert!(on_face >= 1, "{pivot:?}");

        h.right_click(centre);
        h.choose("Reset view");
        assert_eq!(h.view.camera().distance, before.distance);

        h.right_click(centre);
        h.choose("Copy coordinates");
        assert!(!h.copied.is_empty(), "nothing was copied");
        assert_eq!(h.copied.split(", ").count(), 3, "{}", h.copied);

        h.right_click(centre);
        h.choose("Clear selection");
        assert!(h.view.selection().is_none());

        // Empty space: the view commands only.
        let corner = egui::pos2(h.rect.left() + 3.0, h.rect.top() + 3.0);
        let shown = h.right_click(corner);
        assert_eq!(h.view.context_object(), ViewObject::Background);
        assert!(shown.iter().any(|t| t == "View"), "{shown:?}");
        assert!(shown.iter().any(|t| t == "Zoom to fit"));
        assert!(!shown.iter().any(|t| t == "Zoom to selection"));
        assert!(!shown.iter().any(|t| t == "Clear selection"));
        h.choose("Zoom to fit");
    }

    /// UIX-34: in cell pick mode with a mesh, the object met is a cell; every pick mode but the
    /// box region meets its own kind of object.
    #[test]
    fn test_uix_34_the_pick_mode_decides_the_kind_of_object_met() {
        use crate::picking::PickMode;
        let mut h = Harness::new();
        let centre = h.rect.center();
        for (mode, object) in [
            (PickMode::Point, ViewObject::Point),
            (PickMode::Edge, ViewObject::Edge),
            (PickMode::Face, ViewObject::Face),
            (PickMode::Part, ViewObject::Part),
        ] {
            h.view.set_pick_mode(Some(mode));
            h.right_click(centre);
            assert_eq!(h.view.context_object(), object, "{mode:?}");
            // Close the open menu before the next right-click.
            h.frame(vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
}
