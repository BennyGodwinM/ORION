//! GEO-05: the Geometry Workspace's "Transform" panel — scale, move, rotate or mirror the
//! imported geometry by typed numbers. Applying a transform changes the mesh (so it is part of
//! the saved project, Undo and the change history) and adds it to the project's transform list,
//! which the change history names in plain words.

use geometry::transform::{Axis, GeometryTransform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TransformKind {
    #[default]
    Scale,
    Move,
    Rotate,
    Mirror,
}

impl TransformKind {
    pub const ALL: [TransformKind; 4] = [
        TransformKind::Scale,
        TransformKind::Move,
        TransformKind::Rotate,
        TransformKind::Mirror,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TransformKind::Scale => ui_text::tr!("geometry_transform.scale"),
            TransformKind::Move => ui_text::tr!("geometry_transform.move"),
            TransformKind::Rotate => ui_text::tr!("geometry_transform.rotate"),
            TransformKind::Mirror => ui_text::tr!("geometry_transform.mirror"),
        }
    }
}

/// Which typed field a validation error belongs to (focus moves to the first invalid one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformField {
    /// Scale factors, move offset or pivot point: component 0..3.
    Vector(usize),
    /// The second vector (the pivot point for Scale and Rotate): component 0..3.
    Pivot(usize),
    /// The rotation angle or mirror-plane offset.
    Single,
}

/// The panel's typed text, kept as text so a half-typed number is not lost.
#[derive(Clone, Debug, PartialEq)]
pub struct TransformPanel {
    pub kind: TransformKind,
    pub axis: Axis,
    /// Scale factors (X, Y, Z) or move offset (X, Y, Z).
    pub vector: [String; 3],
    /// The pivot point for Scale and Rotate.
    pub pivot: [String; 3],
    /// The rotation angle in degrees, or the mirror plane's position along the axis.
    pub single: String,
    /// The validation error shown next to its field.
    pub error: Option<(TransformField, String)>,
    /// Set when a failed Apply should move focus to the invalid field.
    pub focus_error: bool,
    /// UIX-36: the input whose "Pick" button is armed (set by the Geometry screen).
    pub pick_armed: Option<crate::picking::PickTarget>,
    /// UIX-36: a "Pick" button pressed this frame, for the Geometry screen to arm.
    pub pick_request: Option<crate::picking::PickTarget>,
}

impl Default for TransformPanel {
    fn default() -> Self {
        let mut panel = Self {
            kind: TransformKind::Scale,
            axis: Axis::Z,
            vector: Default::default(),
            pivot: ["0".into(), "0".into(), "0".into()],
            single: String::new(),
            error: None,
            focus_error: false,
            pick_armed: None,
            pick_request: None,
        };
        panel.set_kind(TransformKind::Scale);
        panel
    }
}

pub fn field_id(field: TransformField) -> egui::Id {
    egui::Id::new(("geometry_transform_field", format!("{field:?}")))
}

impl TransformPanel {
    /// Switches the operation and fills its fields with the values that change nothing.
    pub fn set_kind(&mut self, kind: TransformKind) {
        self.kind = kind;
        self.error = None;
        let fill = |v: &str| [v.to_string(), v.to_string(), v.to_string()];
        match kind {
            TransformKind::Scale => self.vector = fill("1"),
            TransformKind::Move => self.vector = fill("0"),
            TransformKind::Rotate => self.single = "90".into(),
            TransformKind::Mirror => self.single = "0".into(),
        }
    }

    /// Parses the typed numbers into a transform, or names the first invalid field and the fix.
    pub fn parse(&self) -> Result<GeometryTransform, (TransformField, String)> {
        let axis_names = ["X", "Y", "Z"];
        let number = |text: &str, field: TransformField, what: String| {
            text.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    (
                        field,
                        ui_text::tr!("geometry_transform.enter_a_number_for", what = what),
                    )
                })
        };
        let vector = |values: &[String; 3], field: fn(usize) -> TransformField, what: &str| {
            let mut out = [0.0; 3];
            for i in 0..3 {
                out[i] = number(&values[i], field(i), format!("{what} {}", axis_names[i]))?;
            }
            Ok::<_, (TransformField, String)>(out)
        };
        let transform = match self.kind {
            TransformKind::Scale => GeometryTransform::Scale {
                factors: vector(
                    &self.vector,
                    TransformField::Vector,
                    ui_text::tr!("geometry_transform.the_scale_factor"),
                )?,
                center: vector(
                    &self.pivot,
                    TransformField::Pivot,
                    ui_text::tr!("geometry_transform.the_pivot_point"),
                )?,
            },
            TransformKind::Move => GeometryTransform::Translate {
                offset: vector(
                    &self.vector,
                    TransformField::Vector,
                    ui_text::tr!("geometry_transform.the_move_distance"),
                )?,
            },
            TransformKind::Rotate => GeometryTransform::Rotate {
                axis: self.axis,
                degrees: number(
                    &self.single,
                    TransformField::Single,
                    ui_text::tr!("geometry_transform.the_angle_in_degrees").into(),
                )?,
                center: vector(
                    &self.pivot,
                    TransformField::Pivot,
                    ui_text::tr!("geometry_transform.the_pivot_point"),
                )?,
            },
            TransformKind::Mirror => GeometryTransform::Mirror {
                axis: self.axis,
                offset: number(
                    &self.single,
                    TransformField::Single,
                    ui_text::tr!(
                        "geometry_transform.the_mirror_plane_s_position",
                        label = self.axis.label()
                    ),
                )?,
            },
        };
        if let Err(e) = transform.validate() {
            let field = match e {
                geometry::transform::TransformError::ZeroScale(axis) => {
                    TransformField::Vector(axis.index())
                }
                geometry::transform::TransformError::NotFinite => TransformField::Single,
            };
            return Err((field, e.to_string()));
        }
        Ok(transform)
    }

    fn text_field(&mut self, ui: &mut egui::Ui, field: TransformField, label: &str) {
        let label = ui.label(label);
        let text = match field {
            TransformField::Vector(i) => &mut self.vector[i],
            TransformField::Pivot(i) => &mut self.pivot[i],
            TransformField::Single => &mut self.single,
        };
        let response = ui
            .add(
                egui::TextEdit::singleline(text)
                    .id(field_id(field))
                    .desired_width(60.0),
            )
            .on_hover_text(match field {
                TransformField::Vector(i) => ui_text::tr!(
                    "geometry_transform.component_of_the",
                    i = ["X", "Y", "Z"][i],
                    value = match self.kind {
                        TransformKind::Scale =>
                            ui_text::tr!("geometry_transform.scale_factor_1_unchanged"),
                        _ => "move",
                    }
                ),
                TransformField::Pivot(i) => ui_text::tr!(
                    "geometry_transform.coordinate_of_the_point_the_transform",
                    i = ["X", "Y", "Z"][i]
                ),
                TransformField::Single => match self.kind {
                    TransformKind::Rotate => {
                        ui_text::tr!("geometry_transform.how_far_to_rotate_in_degrees").to_string()
                    }
                    _ => ui_text::tr!("geometry_transform.where_the_mirror_plane_cuts_its")
                        .to_string(),
                },
            })
            .labelled_by(label.id);
        if self.focus_error && self.error.as_ref().is_some_and(|(f, _)| *f == field) {
            response.request_focus();
            self.focus_error = false;
        }
    }

    fn pick_button(&mut self, ui: &mut egui::Ui, target: crate::picking::PickTarget) {
        if crate::picking::pick_button(ui, target, self.pick_armed) {
            self.pick_request = Some(target);
        }
    }

    /// UIX-36: fills the pivot (or the mirror plane's position on its axis) from a point
    /// picked in the 3D view.
    pub fn apply_pick(&mut self, target: crate::picking::PickTarget, point: [f64; 3]) {
        let text = |v: f64| format!("{}", (v * 1e6).round() / 1e6);
        match target {
            crate::picking::PickTarget::TransformPivot => {
                self.pivot = point.map(text);
            }
            crate::picking::PickTarget::MirrorPlane => {
                let axis = match self.axis {
                    Axis::X => 0,
                    Axis::Y => 1,
                    Axis::Z => 2,
                };
                self.single = text(point[axis]);
            }
            _ => {}
        }
    }

    fn vector_row(&mut self, ui: &mut egui::Ui, title: &str, field: fn(usize) -> TransformField) {
        // F12 (full-app test): the title has its own line, so X, Y and Z (and Pick) stay on one
        // row in the tool column instead of Z wrapping alone onto the next. The unit, the
        // title's bracket, ends the row of numbers it belongs to.
        let (name, unit) = match title.rfind(" (") {
            Some(at) => (&title[..at], Some(&title[at + 1..])),
            None => (title, None),
        };
        ui.label(name);
        ui.horizontal_wrapped(|ui| {
            for (i, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                self.text_field(ui, field(i), axis);
            }
            if let Some(unit) = unit {
                ui.add(egui::Label::new(unit).selectable(false));
            }
            if field(0) == TransformField::Pivot(0) {
                self.pick_button(ui, crate::picking::PickTarget::TransformPivot);
            }
        });
    }

    /// Draws the panel. Returns the transform to apply when Apply was pressed with valid numbers.
    pub fn ui(&mut self, ui: &mut egui::Ui, unit: &str) -> Option<GeometryTransform> {
        ui.label(ui_text::tr!("geometry_transform.transform_geometry"));
        ui.horizontal_wrapped(|ui| {
            for kind in TransformKind::ALL {
                crate::widgets::selectable::wrap_row_before(ui, kind.label());
                if crate::widgets::selectable::selectable_label(ui, self.kind == kind, kind.label())
                    .on_hover_text(ui_text::tr!(
                        "geometry_transform.the_geometry_by_typed_numbers",
                        label = kind.label()
                    ))
                    .clicked()
                    && self.kind != kind
                {
                    self.set_kind(kind);
                }
            }
        });
        if matches!(self.kind, TransformKind::Rotate | TransformKind::Mirror) {
            ui.horizontal_wrapped(|ui| {
                ui.label(if self.kind == TransformKind::Rotate {
                    ui_text::tr!("geometry_transform.axis")
                } else {
                    ui_text::tr!("geometry_transform.plane_normal")
                });
                for axis in Axis::ALL {
                    if crate::widgets::selectable::selectable_label(
                        ui,
                        self.axis == axis,
                        axis.label(),
                    )
                    .on_hover_text(ui_text::tr!(
                        "geometry_transform.use_the_axis",
                        label = axis.label()
                    ))
                    .clicked()
                    {
                        self.axis = axis;
                    }
                }
            });
        }
        match self.kind {
            TransformKind::Scale => {
                self.vector_row(
                    ui,
                    ui_text::tr!("geometry_transform.factor"),
                    TransformField::Vector,
                );
                self.vector_row(
                    ui,
                    &ui_text::tr!("geometry_transform.about_point", unit = unit),
                    TransformField::Pivot,
                );
            }
            TransformKind::Move => self.vector_row(
                ui,
                &ui_text::tr!("geometry_transform.move_by", unit = unit),
                TransformField::Vector,
            ),
            TransformKind::Rotate => {
                ui.horizontal_wrapped(|ui| {
                    self.text_field(
                        ui,
                        TransformField::Single,
                        ui_text::tr!("geometry_transform.angle_degrees"),
                    )
                });
                self.vector_row(
                    ui,
                    &ui_text::tr!("geometry_transform.about_point", unit = unit),
                    TransformField::Pivot,
                );
            }
            TransformKind::Mirror => {
                let label = ui_text::tr!(
                    "geometry_transform.plane_at",
                    label = self.axis.label(),
                    unit = unit
                );
                ui.horizontal_wrapped(|ui| {
                    self.text_field(ui, TransformField::Single, &label);
                    self.pick_button(ui, crate::picking::PickTarget::MirrorPlane);
                });
            }
        }
        if let Some((_, message)) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        let apply = ui
            .add(egui::Button::new(ui_text::tr!(
                "geometry_transform.apply",
                label = self.kind.label()
            )))
            .on_hover_text(ui_text::tr!(
                "geometry_transform.undo_ctrl_z_takes_a_transform"
            ));
        if !apply.clicked() {
            return None;
        }
        match self.parse() {
            Ok(t) => {
                self.error = None;
                Some(t)
            }
            Err(e) => {
                self.error = Some(e);
                self.focus_error = true;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_defaults_change_nothing() {
        let mut panel = TransformPanel::default();
        for kind in [TransformKind::Scale, TransformKind::Move] {
            panel.set_kind(kind);
            let t = panel.parse().unwrap();
            let a = t.affine();
            assert_eq!(a.apply([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0], "{kind:?}");
        }
    }

    #[test]
    fn test_parse_rotate() {
        let mut panel = TransformPanel::default();
        panel.set_kind(TransformKind::Rotate);
        panel.axis = Axis::X;
        assert_eq!(
            panel.parse().unwrap(),
            GeometryTransform::Rotate {
                axis: Axis::X,
                degrees: 90.0,
                center: [0.0; 3]
            }
        );
    }

    #[test]
    fn test_invalid_number_names_field_and_fix() {
        let mut panel = TransformPanel::default();
        panel.set_kind(TransformKind::Move);
        panel.vector[1] = "abc".into();
        let (field, message) = panel.parse().unwrap_err();
        assert_eq!(field, TransformField::Vector(1));
        assert_eq!(message, "Enter a number for the move distance Y.");
    }

    #[test]
    fn test_zero_scale_is_refused_on_its_field() {
        let mut panel = TransformPanel::default();
        panel.vector[2] = "0".into();
        let (field, message) = panel.parse().unwrap_err();
        assert_eq!(field, TransformField::Vector(2));
        assert!(message.contains("Z scale factor is 0"));
    }
}
