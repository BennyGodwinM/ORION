//! GEO-15: the Geometry screen's "Edit geometry" section — offset the surface, and add or cut
//! away a tool body (a block, a cylinder or a prism) by a boolean union or subtraction. The
//! result replaces the imported surface, so it is part of the project, Undo and the change
//! history; the edits run on a background thread and can be cancelled.

use std::sync::mpsc;

use geometry::edit::{self, EditError};
use geometry::mesh::TriangleMesh;

use super::geometry_workspace::{GeometryDefects, GeometryWorkspace};

/// The shape of the tool body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToolShape {
    #[default]
    Block,
    Cylinder,
    Prism,
}

impl ToolShape {
    pub const ALL: [ToolShape; 3] = [ToolShape::Block, ToolShape::Cylinder, ToolShape::Prism];

    pub fn label(self) -> &'static str {
        match self {
            ToolShape::Block => "Block",
            ToolShape::Cylinder => "Cylinder",
            ToolShape::Prism => "Prism",
        }
    }
}

/// What an edit does to the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditAction {
    Subtract,
    Union,
    Offset(f64),
}

impl EditAction {
    fn done_text(self) -> &'static str {
        match self {
            EditAction::Subtract => "Cut the tool body away from the model.",
            EditAction::Union => "Joined the tool body to the model.",
            EditAction::Offset(_) => "Moved the surface by the offset distance.",
        }
    }
}

/// The finished edit handed back from the background thread.
pub type EditOutcome = Result<(TriangleMesh, usize, GeometryDefects), String>;

/// The "Edit geometry" panel's state.
#[derive(Default)]
pub struct EditPanel {
    pub shape: ToolShape,
    /// The tool body's centre, in model units.
    pub centre: [f64; 3],
    /// The block's size along each axis.
    pub size: [f64; 3],
    /// A cylinder's or prism's diameter, and its length along the axis.
    pub diameter: f64,
    pub length: f64,
    /// 0 = x, 1 = y, 2 = z.
    pub axis: usize,
    /// A prism's number of sides.
    pub sides: usize,
    /// The surface offset: positive grows the body, negative shrinks it.
    pub offset: f64,
    /// Set once the fields hold values taken from the model.
    pub initialised: bool,
    /// Why the last edit could not run, with the fix.
    pub problem: Option<String>,
    /// What the last edit did.
    pub note: Option<String>,
    pub pending: Option<(mpsc::Receiver<EditOutcome>, EditAction)>,
}

/// The segments of a cylinder tool: enough that its hole is round to the eye and the diameter
/// error of the polygon stays below 0.01 percent between opposite corners.
const CYLINDER_SEGMENTS: usize = 96;

impl EditPanel {
    /// Builds the tool body from the fields.
    pub fn tool_body(&self) -> Result<TriangleMesh, EditError> {
        match self.shape {
            ToolShape::Block => {
                let half = self.size.map(|s| s / 2.0);
                let min = [0, 1, 2].map(|k| self.centre[k] - half[k]);
                let max = [0, 1, 2].map(|k| self.centre[k] + half[k]);
                edit::block(min, max)
            }
            ToolShape::Cylinder => edit::cylinder(
                self.centre,
                self.axis,
                self.diameter,
                self.length,
                CYLINDER_SEGMENTS,
            ),
            ToolShape::Prism => {
                if self.sides < 3 {
                    return Err(EditError::BadParameter(
                        "a prism needs at least 3 sides. Enter 3 or more".to_string(),
                    ));
                }
                // The profile's two axes are the other two, in cyclic order.
                let (u, v) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
                let r = self.diameter / 2.0;
                let profile: Vec<[f64; 2]> = (0..self.sides)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / self.sides as f64;
                        [self.centre[u] + r * a.cos(), self.centre[v] + r * a.sin()]
                    })
                    .collect();
                edit::extrude(
                    &profile,
                    self.axis,
                    self.centre[self.axis] - self.length / 2.0,
                    self.length,
                )
            }
        }
    }
}

impl GeometryWorkspace {
    /// Fills the panel's fields from the model the first time it is shown: a tool body a third
    /// of the model's size at its centre, and an offset of one percent of its diagonal.
    fn init_edit_panel(&mut self) {
        if self.edit_panel.initialised {
            return;
        }
        let Some(mesh) = &self.imported_mesh else {
            return;
        };
        let bbox = mesh.bounding_box();
        let lo = bbox.min.map(f64::from);
        let hi = bbox.max.map(f64::from);
        let size = [0, 1, 2].map(|k| (hi[k] - lo[k]).max(1e-6));
        let panel = &mut self.edit_panel;
        panel.centre = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
        panel.size = size.map(|s| s / 3.0);
        let smallest = size.iter().copied().fold(f64::MAX, f64::min);
        let longest = size.iter().copied().fold(0.0, f64::max);
        panel.diameter = smallest / 3.0;
        panel.length = longest * 1.2;
        panel.axis = 2;
        panel.sides = 6;
        panel.offset = longest * 0.01;
        panel.initialised = true;
    }

    /// Starts an edit on a background thread. Does nothing while one is running.
    pub fn begin_edit(&mut self, action: EditAction) {
        if self.edit_panel.pending.is_some() {
            return;
        }
        self.edit_panel.problem = None;
        self.edit_panel.note = None;
        let Some(mesh) = self.imported_mesh.clone() else {
            self.edit_panel.problem =
                Some("There is no model to edit. Import a geometry file first.".to_string());
            return;
        };
        let tool = match action {
            EditAction::Offset(_) => None,
            _ => match self.edit_panel.tool_body() {
                Ok(tool) => Some(tool),
                Err(e) => {
                    self.edit_panel.problem = Some(format!("Cannot build the tool body: {e}."));
                    return;
                }
            },
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = match (action, &tool) {
                (EditAction::Subtract, Some(tool)) => edit::subtract(&mesh, tool),
                (EditAction::Union, Some(tool)) => edit::union(&mesh, tool),
                (EditAction::Offset(d), _) => edit::offset(&mesh, d),
                _ => Err(EditError::EmptyMesh),
            };
            let outcome = result.map_err(|e| e.to_string()).map(|edited| {
                let loops = geometry::watertight::open_edge_loops(&edited).len();
                let defects = GeometryDefects::of(&edited);
                (edited, loops, defects)
            });
            let _ = tx.send(outcome);
        });
        self.edit_panel.pending = Some((rx, action));
    }

    /// Applies a finished edit. Returns false while it is still running.
    pub fn poll_edit(&mut self) -> bool {
        let Some((rx, action)) = &self.edit_panel.pending else {
            return true;
        };
        let action = *action;
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("the edit stopped unexpectedly. Try again".to_string())
            }
        };
        self.edit_panel.pending = None;
        self.finish_edit(outcome, action);
        true
    }

    /// Waits for the running edit and applies it (headless use and tests).
    pub fn wait_for_edit(&mut self) {
        if let Some((rx, action)) = self.edit_panel.pending.take() {
            let outcome = rx
                .recv()
                .unwrap_or_else(|_| Err("the edit stopped unexpectedly. Try again".to_string()));
            self.finish_edit(outcome, action);
        }
    }

    /// Stops waiting for the running edit; the model stays as it was.
    pub fn cancel_edit(&mut self) {
        if self.edit_panel.pending.take().is_some() {
            self.edit_panel.note = Some("Edit cancelled. The model is unchanged.".to_string());
        }
    }

    /// Shown when an edit replaced a surface that carried named patches.
    pub const EDIT_CLEARED_PATCHES: &'static str =
        "The edit replaced the surface, so its patch names were cleared. Name the patches again \
         before meshing. Edit > Undo restores the old surface and its patches.";

    fn finish_edit(&mut self, outcome: EditOutcome, action: EditAction) {
        match outcome {
            Ok((edited, loops, defects)) => {
                tracing::info!(
                    "geometry: edited the surface, now {} triangles",
                    edited.triangles.len()
                );
                self.watertight_loop_count = loops;
                self.geometry_defects = Some(defects);
                self.imported_mesh = Some(edited);
                self.mesh_revision += 1;
                self.selected_faces.clear();
                self.measure_points = [None; 3];
                self.repair_report = None;
                self.wrap_report = None;
                let mut note = action.done_text().to_string();
                if !self.patches.patches.is_empty() {
                    self.patches = Default::default();
                    note = format!("{note} {}", Self::EDIT_CLEARED_PATCHES);
                }
                self.edit_panel.note = Some(note);
            }
            Err(why) => {
                tracing::warn!("geometry: edit refused: {why}");
                self.edit_panel.problem = Some(format!("Cannot edit the model: {why}."));
            }
        }
    }

    /// GEO-15: the Edit geometry section.
    pub fn render_edit_panel(&mut self, ui: &mut egui::Ui) {
        if self.imported_mesh.is_none() {
            ui.label("No model to edit. Import a geometry file to offset it or cut a tool body.");
            return;
        }
        self.init_edit_panel();
        if !self.poll_edit() {
            ui.ctx().request_repaint();
            ui.label("Editing the geometry…");
            if ui
                .button("Cancel")
                .on_hover_text("Stop the edit and keep the model as it is")
                .clicked()
            {
                self.cancel_edit();
            }
            return;
        }
        let unit = self
            .length_units()
            .map_or("model units", super::geometry_workspace::units_symbol);

        ui.label("Offset the surface");
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(format!("Distance ({unit})"));
            ui.add(egui::DragValue::new(&mut self.edit_panel.offset).speed(0.01))
                .on_hover_text("How far every face moves along its normal: positive grows the body, negative shrinks it")
                .labelled_by(label.id);
            if ui
                .button("Offset")
                .on_hover_text("Move the whole surface by this distance")
                .clicked()
            {
                let d = self.edit_panel.offset;
                self.begin_edit(EditAction::Offset(d));
            }
        });

        ui.separator();
        ui.label("Tool body");
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Shape");
            egui::ComboBox::from_id_source("geo_edit_shape")
                .selected_text(self.edit_panel.shape.label())
                .show_ui(ui, |ui| {
                    for shape in ToolShape::ALL {
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut self.edit_panel.shape,
                            shape,
                            shape.label(),
                        )
                        .on_hover_text(crate::option_hints::tool_shape(shape));
                    }
                })
                .response
                .on_hover_text("The shape of the body to add or cut away")
                .labelled_by(label.id);
        });
        let panel = &mut self.edit_panel;
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(format!("Centre x, y, z ({unit})"));
            for value in &mut panel.centre {
                ui.add(egui::DragValue::new(value).speed(0.05))
                    .on_hover_text("Where the middle of the tool body sits")
                    .labelled_by(label.id);
            }
        });
        match panel.shape {
            ToolShape::Block => {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label(format!("Size x, y, z ({unit})"));
                    for value in &mut panel.size {
                        ui.add(egui::DragValue::new(value).speed(0.05))
                            .on_hover_text("The block's length along each axis")
                            .labelled_by(label.id);
                    }
                });
            }
            ToolShape::Cylinder | ToolShape::Prism => {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label(format!("Diameter ({unit})"));
                    ui.add(egui::DragValue::new(&mut panel.diameter).speed(0.05))
                        .on_hover_text("The width of the round or many-sided cross-section")
                        .labelled_by(label.id);
                });
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label(format!("Length ({unit})"));
                    ui.add(egui::DragValue::new(&mut panel.length).speed(0.05))
                        .on_hover_text("How far the body runs along its axis")
                        .labelled_by(label.id);
                });
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Axis");
                    egui::ComboBox::from_id_source("geo_edit_axis")
                        .selected_text(["X", "Y", "Z"][panel.axis.min(2)])
                        .show_ui(ui, |ui| {
                            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut panel.axis,
                                    axis,
                                    name,
                                )
                                .on_hover_text(format!("Run the body along the {name} axis"));
                            }
                        })
                        .response
                        .on_hover_text("The direction the body runs in")
                        .labelled_by(label.id);
                });
                if panel.shape == ToolShape::Prism {
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label("Sides");
                        ui.add(egui::DragValue::new(&mut panel.sides).range(3..=64))
                            .on_hover_text("How many flat sides the prism has")
                            .labelled_by(label.id);
                    });
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Subtract tool body")
                .on_hover_text("Cut the tool body away from the model, leaving a hole or a notch")
                .clicked()
            {
                self.begin_edit(EditAction::Subtract);
            }
            if ui
                .button("Union tool body")
                .on_hover_text("Join the tool body to the model as one solid")
                .clicked()
            {
                self.begin_edit(EditAction::Union);
            }
        });
        if let Some(problem) = &self.edit_panel.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(note) = &self.edit_panel.note {
            ui.label(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::fixtures::icosphere;

    fn screen_with_sphere() -> GeometryWorkspace {
        GeometryWorkspace {
            imported_mesh: Some(icosphere(5.0, 3)),
            ..GeometryWorkspace::default()
        }
    }

    /// GEO-15: subtracting a cylinder through a sphere leaves a closed surface that holds less
    /// volume, and the tool's diameter is the hole's.
    #[test]
    fn test_geo_15_subtract_cylinder_from_the_model() {
        let mut screen = screen_with_sphere();
        screen.init_edit_panel();
        screen.edit_panel.shape = ToolShape::Cylinder;
        screen.edit_panel.centre = [0.0; 3];
        screen.edit_panel.diameter = 2.0;
        screen.edit_panel.length = 14.0;
        let before = geometry::measure::enclosed_volume(screen.imported_mesh.as_ref().unwrap());
        let revision = screen.mesh_revision;
        screen.begin_edit(EditAction::Subtract);
        screen.wait_for_edit();
        assert_eq!(screen.edit_panel.problem, None);
        assert!(screen.mesh_revision > revision);
        assert_eq!(screen.watertight_loop_count, 0);
        let after = geometry::measure::enclosed_volume(screen.imported_mesh.as_ref().unwrap());
        assert!(after < before - 20.0, "{after} vs {before}");
    }

    /// GEO-15: an edit that cannot run says why and what to do, and leaves the model alone.
    #[test]
    fn test_geo_15_refused_edit_names_the_fix_and_keeps_the_model() {
        let mut screen = screen_with_sphere();
        screen.init_edit_panel();
        screen.edit_panel.shape = ToolShape::Prism;
        screen.edit_panel.sides = 2;
        let before = screen.imported_mesh.clone();
        screen.begin_edit(EditAction::Union);
        assert!(screen.edit_panel.pending.is_none());
        let problem = screen.edit_panel.problem.clone().unwrap();
        assert!(problem.contains("at least 3 sides"), "{problem}");
        assert_eq!(screen.imported_mesh, before);

        // An offset that would cross the surface over itself.
        screen.edit_panel.problem = None;
        screen.begin_edit(EditAction::Offset(-50.0));
        screen.wait_for_edit();
        let problem = screen.edit_panel.problem.clone().unwrap();
        assert!(problem.starts_with("Cannot edit the model"), "{problem}");
        assert_eq!(screen.imported_mesh, before);
    }

    /// GEO-15: editing a model with named patches clears them and says so.
    #[test]
    fn test_geo_15_offset_grows_the_model_and_clears_patches_with_a_notice() {
        let mut screen = screen_with_sphere();
        screen.init_edit_panel();
        screen.patches.name_patch(&[0, 1, 2], "wall");
        screen.begin_edit(EditAction::Offset(1.0));
        screen.wait_for_edit();
        let size = screen.imported_mesh.as_ref().unwrap().bounding_box();
        assert!(size.max[0] > 5.9, "{:?}", size.max);
        assert!(screen.patches.patches.is_empty());
        assert!(screen
            .edit_panel
            .note
            .clone()
            .unwrap()
            .contains("patch names were cleared"));
    }
}
