//! PST-03: volume rendering in Post-Processing. A cell field is sampled onto a voxel grid once
//! (when its field, time, mesh or detail changes), and the grid is ray-marched into a picture
//! that is drawn over the 3D view each time the camera, opacity or colour range changes. While
//! it is shown the boundary faces are left out, as for the iso-surface, so they do not hide it.

use super::*;
use post_processing::volume_render::{
    self, OpacityMode, Transfer, VolumeGrid, DEFAULT_STRENGTH, STRENGTH_RANGE,
};

/// PST-03: the volume rendering's controls.
pub const SHOW_VOLUME_LABEL: ui_text::Text =
    ui_text::text!("post_processing.volume.show_volume_label");
pub const VOLUME_FIELD_LABEL: ui_text::Text =
    ui_text::text!("post_processing.volume.volume_field_label");
pub const VOLUME_OPACITY_LABEL: ui_text::Text =
    ui_text::text!("post_processing.volume.volume_opacity_label");
pub const VOLUME_STRENGTH_LABEL: ui_text::Text =
    ui_text::text!("post_processing.volume.volume_strength_label");
pub const VOLUME_DETAIL_LABEL: ui_text::Text =
    ui_text::text!("post_processing.volume.volume_detail_label");

/// The picture's longest side in pixels (the picture is stretched to the view).
const IMAGE_LONG_SIDE: f32 = 220.0;

/// How finely the field is sampled: voxels along the mesh's longest side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VolumeDetail {
    Draft,
    #[default]
    Standard,
    Fine,
}

impl VolumeDetail {
    pub const ALL: [VolumeDetail; 3] = [
        VolumeDetail::Draft,
        VolumeDetail::Standard,
        VolumeDetail::Fine,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VolumeDetail::Draft => ui_text::tr!("post_processing.volume.draft_32_voxels"),
            VolumeDetail::Standard => ui_text::tr!("post_processing.volume.standard_48_voxels"),
            VolumeDetail::Fine => ui_text::tr!("post_processing.volume.fine_80_voxels"),
        }
    }

    pub fn voxels(self) -> usize {
        match self {
            VolumeDetail::Draft => 32,
            VolumeDetail::Standard => volume_render::DEFAULT_RESOLUTION,
            VolumeDetail::Fine => 80,
        }
    }
}

/// What the grid was built for: field, time, cell count, voxels.
type GridKey = (String, String, usize, usize);

/// What the picture was rendered for: camera, picture size, opacity, colour range and map, and
/// the grid's identity.
#[derive(Clone, Debug, PartialEq)]
struct ImageKey {
    camera: [u32; 6],
    size: [usize; 2],
    mode: OpacityMode,
    strength: u64,
    range: (u64, u64),
    map: theme::ColourMap,
    grid: GridKey,
}

/// The volume rendering's state, kept by `PostProcessing`.
pub struct VolumeState {
    pub show: bool,
    /// Empty: the colour field.
    pub field: String,
    pub mode: OpacityMode,
    pub strength: f64,
    pub detail: VolumeDetail,
    pub(super) grid: Option<Result<VolumeGrid, String>>,
    pub(super) grid_key: Option<GridKey>,
    image: Option<(ImageKey, egui::TextureHandle)>,
    /// How many pictures have been rendered (a redraw with nothing changed renders none).
    pub renders: usize,
}

impl Default for VolumeState {
    fn default() -> Self {
        Self {
            show: false,
            field: String::new(),
            mode: OpacityMode::default(),
            strength: DEFAULT_STRENGTH,
            detail: VolumeDetail::default(),
            grid: None,
            grid_key: None,
            image: None,
            renders: 0,
        }
    }
}

impl PostProcessing {
    /// The volume field: the chosen one if it exists, else the colour field.
    pub fn effective_volume_field(&self) -> Option<String> {
        let names = self.field_names();
        names
            .iter()
            .find(|n| **n == self.volume.field)
            .or_else(|| names.iter().find(|n| **n == self.color_field))
            .or_else(|| names.first())
            .cloned()
    }

    /// True when the volume is drawn (it has a grid with at least one value), which replaces the
    /// boundary faces.
    pub(super) fn volume_shown(&self) -> bool {
        matches!(&self.volume.grid, Some(Ok(g)) if g.filled() > 0)
    }

    /// (Re)builds the voxel grid when the field, time, mesh or detail changed.
    pub(super) fn recompute_volume(&mut self) {
        if !self.volume.show || self.low_quality {
            if self.volume.grid.is_some() || self.volume.grid_key.is_some() {
                self.volume.grid = None;
                self.volume.grid_key = None;
                self.volume.image = None;
                self.mesh_dirty = true;
            }
            return;
        }
        let Some(name) = self.effective_volume_field() else {
            if self.volume.grid.take().is_some() {
                self.mesh_dirty = true;
            }
            self.volume.grid_key = None;
            return;
        };
        let key = (
            name.clone(),
            self.time_name.clone(),
            self.cell_count(),
            self.volume.detail.voxels(),
        );
        if self.volume.grid_key.as_ref() == Some(&key) {
            return;
        }
        self.volume.grid_key = Some(key);
        self.volume.image = None;
        self.mesh_dirty = true;
        self.volume.grid = Some(self.make_volume(&name));
    }

    fn make_volume(&mut self, name: &str) -> Result<VolumeGrid, String> {
        let shown = self.display_name(name);
        let cells = self.cell_magnitudes(name).ok_or_else(|| {
            ui_text::tr!(
                "post_processing.volume.volume_rendering_is_not_available_at",
                shown = shown
            )
        })?;
        if self.slice_mesh.is_none() {
            let mesh = ExportMesh::load(&self.case_dir).map_err(|e| {
                ui_text::tr!(
                    "post_processing.volume.the_volume_rendering_could_not_be",
                    e = e
                )
            })?;
            self.slice_mesh = Some(mesh);
        }
        let mesh = self.slice_mesh.as_ref().ok_or_else(String::new)?;
        let grid =
            volume_render::build_grid(mesh, &cells, self.volume.detail.voxels()).map_err(|e| {
                ui_text::tr!(
                    "post_processing.volume.the_volume_rendering_could_not_be_2",
                    e = e
                )
            })?;
        if grid.filled() == 0 {
            return Err(ui_text::tr!(
                "post_processing.volume.volume_rendering_has_no_values_inside",
                shown = shown
            ));
        }
        Ok(grid)
    }

    /// The (low, high) the volume's colours and opacity span: the colour range when the volume
    /// field is the colour field (so the colour bar matches), else the field's own range.
    pub fn volume_range(&self) -> Option<(f64, f64)> {
        let name = self.effective_volume_field()?;
        if name == self.color_field {
            return self.colour_range();
        }
        match self.volume.grid.as_ref()? {
            Ok(grid) => grid.range(),
            Err(_) => None,
        }
    }

    /// "Volume rendering: p, 48 x 24 x 24 voxels, range A to B Pa", or why there is none.
    pub(super) fn volume_line(&self) -> Option<String> {
        match self.volume.grid.as_ref()? {
            Err(e) => Some(e.clone()),
            Ok(grid) => {
                let name = self.effective_volume_field()?;
                let (lo, hi) = self.volume_range()?;
                Some(ui_text::tr!(
                    "post_processing.volume.volume_rendering_x_x_voxels_filled",
                    display_name = self.display_name(&name),
                    dims = grid.dims[0],
                    dims2 = grid.dims[1],
                    dims3 = grid.dims[2],
                    filled = grid.filled(),
                    lo = format_number(lo),
                    unit_of = with_unit(format_number(hi), &self.unit_of(&name))
                ))
            }
        }
    }

    /// The "Show volume rendering" checkbox, with the field, opacity, strength and detail
    /// selectors under it while it is ticked.
    pub fn render_volume_inputs(&mut self, ui: &mut egui::Ui) {
        let mut changed = ui
            .checkbox(&mut self.volume.show, SHOW_VOLUME_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.volume.draw_the_whole_field_as_a"
            ))
            .changed();
        if self.volume.show {
            let names = self.field_names();
            let current = self.effective_volume_field().unwrap_or_default();
            let mut chosen = current.clone();
            egui::ComboBox::from_label(VOLUME_FIELD_LABEL)
                .selected_text(self.display_name(&current))
                .show_ui(ui, |ui| {
                    for name in &names {
                        let shown = self.display_name(name);
                        crate::widgets::selectable::selectable_value(
                            ui,
                            &mut chosen,
                            name.clone(),
                            shown,
                        )
                        .on_hover_text(ui_text::tr!(
                            "post_processing.volume.draw_the_volume_from_the_field",
                            name = name
                        ));
                    }
                })
                .response
                .on_hover_text(ui_text::tr!(
                    "post_processing.volume.choose_the_field_drawn_as_a"
                ));
            if chosen != current {
                self.volume.field = chosen;
                changed = true;
            }
            let mut mode = self.volume.mode;
            ui.horizontal(|ui| {
                egui::ComboBox::from_label(VOLUME_OPACITY_LABEL)
                    .selected_text(mode.label())
                    .show_ui(ui, |ui| {
                        for m in OpacityMode::ALL {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut mode,
                                m,
                                m.label(),
                            )
                            .on_hover_text(crate::option_hints::opacity(m));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "post_processing.volume.choose_how_values_map_to_see"
                    ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.volume_opacity");
            });
            // Opacity only changes the picture, not the grid: no `refresh_view` needed.
            self.volume.mode = mode;
            ui.add(
                egui::Slider::new(
                    &mut self.volume.strength,
                    STRENGTH_RANGE.0..=STRENGTH_RANGE.1,
                )
                .logarithmic(true)
                .text(VOLUME_STRENGTH_LABEL),
            )
            .on_hover_text(ui_text::tr!(
                "post_processing.volume.set_how_solid_the_volume_looks"
            ));
            let mut detail = self.volume.detail;
            ui.horizontal(|ui| {
                egui::ComboBox::from_label(VOLUME_DETAIL_LABEL)
                    .selected_text(detail.label())
                    .show_ui(ui, |ui| {
                        for d in VolumeDetail::ALL {
                            crate::widgets::selectable::selectable_value(
                                ui,
                                &mut detail,
                                d,
                                d.label(),
                            )
                            .on_hover_text(crate::option_hints::volume_detail(d));
                        }
                    })
                    .response
                    .on_hover_text(ui_text::tr!(
                        "post_processing.volume.choose_how_finely_the_volume_is"
                    ));
                // not-ui-text: option help id (option_help.txt, options.csv)
                crate::option_help::button(ui, "post.volume_detail");
            });
            if detail != self.volume.detail {
                self.volume.detail = detail;
                changed = true;
            }
        }
        if changed {
            self.refresh_view();
        }
    }

    /// Renders the picture for the current camera (only when something it depends on changed)
    /// and paints it over `rect`.
    pub fn draw_volume(&mut self, ui: &egui::Ui, viewport: &MeshViewport, rect: egui::Rect) {
        let (Some(Ok(grid)), Some((low, high))) = (&self.volume.grid, self.volume_range()) else {
            return;
        };
        if !self.volume.show || rect.width() < 2.0 || rect.height() < 2.0 {
            return;
        }
        let (Some(grid_key), map) = (self.volume.grid_key.clone(), self.colour_map) else {
            return;
        };
        let scale = IMAGE_LONG_SIDE / rect.width().max(rect.height());
        let size = [
            ((rect.width() * scale).round() as usize).max(1),
            ((rect.height() * scale).round() as usize).max(1),
        ];
        let camera = *viewport.camera();
        let key = ImageKey {
            camera: [
                camera.yaw.to_bits(),
                camera.pitch.to_bits(),
                camera.distance.to_bits(),
                camera.pivot[0].to_bits(),
                camera.pivot[1].to_bits(),
                camera.pivot[2].to_bits(),
            ],
            size,
            mode: self.volume.mode,
            strength: self.volume.strength.to_bits(),
            range: (low.to_bits(), high.to_bits()),
            map,
            grid: grid_key,
        };
        let current = matches!(&self.volume.image, Some((k, _)) if *k == key);
        if !current {
            let transfer = Transfer {
                low,
                high,
                mode: self.volume.mode,
                strength: self.volume.strength,
                colour: &move |t| map.sample(t),
            };
            let ray = move |x: usize, y: usize| {
                let pos = egui::pos2(
                    rect.left() + (x as f32 + 0.5) / size[0] as f32 * rect.width(),
                    rect.top() + (y as f32 + 0.5) / size[1] as f32 * rect.height(),
                );
                let (o, d) = camera.screen_to_ray(pos, rect);
                (o.map(f64::from), d.map(f64::from))
            };
            let image = volume_render::render(grid, &transfer, size[0], size[1], &ray);
            let colour_image = egui::ColorImage {
                size,
                pixels: image
                    .pixels
                    .iter()
                    .map(|p| egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
                    .collect(),
            };
            let texture = ui.ctx().load_texture(
                "post-processing-volume",
                colour_image,
                egui::TextureOptions::LINEAR,
            );
            self.volume.image = Some((key, texture));
            self.volume.renders += 1;
        }
        if let Some((_, texture)) = &self.volume.image {
            ui.painter_at(rect).image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }

    /// The picture's pixels from the last render, row by row, for tests: `(width, height, rgba)`.
    pub fn volume_picture_size(&self) -> Option<[usize; 2]> {
        self.volume.image.as_ref().map(|(k, _)| k.size)
    }
}
