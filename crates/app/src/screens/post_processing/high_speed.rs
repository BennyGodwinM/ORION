//! ADV-04 / ADV-06 / ADV-11: the high-speed views of the Post-Processing screen — the wall heat
//! flux and the Stanton number painted on the wall patches, and the shock as a surface.
//!
//! Both are computed from the case's own files when the user asks (not on every load): the wall
//! heat reads the `wallHeatFlux` the solver wrote, the shock sensor reads `p`, `U`, `T` and the
//! mesh. Each has explicit states: off, a result, or the error with the fix.

use super::{ColourBar, PostProcessing};
use post_processing::shock_surface::{detect_shock_surface, ShockOptions, ShockSurface};
use post_processing::wall_heat::{wall_heat, WallHeat, WallHeatQuantity};

pub const WALL_HEAT_TITLE: ui_text::Text =
    ui_text::text!("post_processing.high_speed.wall_heat_title");
pub const COLOUR_WALLS_BY_FLUX_LABEL: ui_text::Text =
    ui_text::text!("post_processing.high_speed.colour_walls_by_flux_label");
pub const COLOUR_WALLS_BY_STANTON_LABEL: ui_text::Text =
    ui_text::text!("post_processing.high_speed.colour_walls_by_stanton_label");
pub const SHOW_SHOCK_LABEL: ui_text::Text =
    ui_text::text!("post_processing.high_speed.show_shock_label");

/// The grey of boundary faces that are not wall patches while a wall quantity is shown.
const NON_WALL_GREY: [f32; 3] = [0.30, 0.31, 0.34];
/// The colour a wall face with no Stanton number is painted.
const NO_VALUE_GREY: [f32; 3] = [0.45, 0.45, 0.48];

/// What the user chose, and what was worked out for it.
#[derive(Default)]
pub struct HighSpeed {
    /// Paint the wall patches by this quantity; `None` keeps the field colouring.
    pub wall_quantity: Option<WallHeatQuantity>,
    wall: Option<Result<WallHeat, String>>,
    wall_key: Option<(String, usize)>,
    pub show_shock: bool,
    shock: Option<Result<ShockSurface, String>>,
    shock_key: Option<(String, usize)>,
    /// A shock threshold the user typed (fraction of the largest pressure gradient).
    pub shock_threshold_text: String,
}

impl HighSpeed {
    pub fn wall(&self) -> Option<&Result<WallHeat, String>> {
        self.wall.as_ref()
    }

    pub fn shock(&self) -> Option<&Result<ShockSurface, String>> {
        self.shock.as_ref()
    }

    /// The shock's triangles when it is shown and found.
    pub fn shock_triangles(&self) -> Option<&ShockSurface> {
        match (&self.shock, self.show_shock) {
            (Some(Ok(s)), true) => Some(s),
            _ => None,
        }
    }

    /// The painted quantity's data when the wall painting is on and worked out.
    pub fn painted(&self) -> Option<(&WallHeat, WallHeatQuantity)> {
        match (&self.wall, self.wall_quantity) {
            (Some(Ok(w)), Some(q)) => Some((w, q)),
            _ => None,
        }
    }

    /// Forgets both results (a new case, or new files).
    pub fn reset(&mut self) {
        self.wall = None;
        self.wall_key = None;
        self.shock = None;
        self.shock_key = None;
    }
}

/// A value to four significant figures: plain between 0.01 and a million, otherwise scientific.
fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v == 0.0 { "0".into() } else { v.to_string() };
    }
    let e = v.abs().log10().floor() as i32;
    if (-2..6).contains(&e) {
        let decimals = (3 - e).max(0) as usize;
        format!("{v:.decimals$}")
    } else {
        format!("{v:.3e}")
    }
}

fn quantity_title(q: WallHeatQuantity) -> &'static str {
    match q {
        WallHeatQuantity::HeatFlux => ui_text::tr!("post_processing.high_speed.wall_heat_flux_w_m"),
        WallHeatQuantity::Stanton => {
            ui_text::tr!("post_processing.high_speed.stanton_number_dimensionless")
        }
    }
}

impl PostProcessing {
    /// (Re)computes what the high-speed views show when their inputs changed.
    pub(super) fn recompute_high_speed(&mut self) {
        let key = (self.time_name.clone(), self.cell_count());
        if self.high_speed.wall_quantity.is_some() {
            if self.high_speed.wall_key.as_ref() != Some(&key) {
                self.high_speed.wall_key = Some(key.clone());
                self.high_speed.wall = Some(match &self.poly_mesh {
                    Some(mesh) => wall_heat(&self.case_dir, &self.time_name, mesh),
                    None => {
                        Err(ui_text::tr!("post_processing.high_speed.load_a_case_first").into())
                    }
                });
                self.mesh_dirty = true;
            }
        } else if self.high_speed.wall.is_some() {
            self.high_speed.wall = None;
            self.high_speed.wall_key = None;
            self.mesh_dirty = true;
        }
        if self.high_speed.show_shock {
            if self.high_speed.shock_key.as_ref() != Some(&key) {
                self.high_speed.shock_key = Some(key);
                self.high_speed.shock = Some(self.make_shock());
                self.mesh_dirty = true;
            }
        } else if self.high_speed.shock.is_some() {
            self.high_speed.shock = None;
            self.high_speed.shock_key = None;
            self.mesh_dirty = true;
        }
    }

    /// The fraction of the largest pressure gradient the shock layer must reach: the typed one,
    /// or the default.
    pub fn shock_threshold(&self) -> Result<f64, String> {
        let text = self.high_speed.shock_threshold_text.trim();
        if text.is_empty() {
            return Ok(ShockOptions::default().strength_fraction);
        }
        text.parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0 && *v < 1.0)
            .ok_or_else(|| {
                ui_text::tr!("post_processing.high_speed.the_shock_threshold_must_be_a").to_string()
            })
    }

    fn make_shock(&mut self) -> Result<ShockSurface, String> {
        let strength_fraction = self.shock_threshold()?;
        let n = self.cell_count();
        let fields = self
            .fields
            .as_ref()
            .ok_or(ui_text::tr!("post_processing.high_speed.load_a_case_first"))?;
        let p = fields.scalar_values("p", n).ok_or(ui_text::tr!(
            "post_processing.high_speed.the_shock_needs_the_pressure_p"
        ))?;
        let u = fields.vector_values("U", n).ok_or(ui_text::tr!(
            "post_processing.high_speed.the_shock_needs_the_velocity_u"
        ))?;
        let t = fields.scalar_values("T", n).ok_or(ui_text::tr!(
            "post_processing.high_speed.the_shock_needs_the_temperature_t"
        ))?;
        let gas = match post_processing::derived_fields::read_case_ideal_gas(&self.case_dir) {
            Some(Ok(gas)) => gas,
            Some(Err(e)) => {
                return Err(ui_text::tr!(
                    "post_processing.high_speed.the_gas_could_not_be_read",
                    e = e
                ))
            }
            None => {
                return Err(ui_text::tr!(
                    "post_processing.high_speed.an_incompressible_case_has_no_shock"
                )
                .to_string())
            }
        };
        let sound: Vec<f64> = t.iter().map(|t| gas.speed_of_sound(*t)).collect();
        if self.slice_mesh.is_none() {
            let mesh =
                post_processing::vtk_export::ExportMesh::load(&self.case_dir).map_err(|e| {
                    ui_text::tr!(
                        "post_processing.high_speed.the_shock_could_not_be_found",
                        e = e
                    )
                })?;
            self.slice_mesh = Some(mesh);
        }
        let mesh = self.slice_mesh.as_ref().ok_or_else(String::new)?;
        detect_shock_surface(mesh, &p, &u, &sound, ShockOptions { strength_fraction })
    }

    /// The legend and bar of the wall painting, if it is on and worked out.
    pub(super) fn wall_heat_legend(&self) -> Option<(String, ColourBar)> {
        let (heat, q) = self.high_speed.painted()?;
        let (lo, hi) = heat.range(q)?;
        Some((
            ui_text::tr!(
                "post_processing.high_speed.colour_on_the_wall_patches_from",
                q = quantity_title(q),
                lo = short(lo),
                hi = short(hi)
            ),
            ColourBar {
                title: quantity_title(q).to_string(),
                low: short(lo),
                high: short(hi),
            },
        ))
    }

    /// The colour of boundary face `face` while the wall painting is on.
    pub(super) fn wall_face_colour(&self, face: usize) -> Option<[f32; 3]> {
        let (heat, q) = self.high_speed.painted()?;
        let Some((lo, hi)) = heat.range(q) else {
            return Some(NO_VALUE_GREY);
        };
        Some(match heat.face_value(face, q) {
            Some(v) => {
                let t = if hi > lo {
                    ((v - lo) / (hi - lo)) as f32
                } else {
                    0.5
                };
                self.colour_map.sample(t)
            }
            None if heat.locate(face).is_some() => NO_VALUE_GREY,
            None => NON_WALL_GREY,
        })
    }

    /// The text lines of the wall heat section: one per wall patch, or why there are none.
    pub fn wall_heat_lines(&self) -> Vec<String> {
        match self.high_speed.wall() {
            None => vec![
                ui_text::tr!("post_processing.high_speed.tick_a_colouring_to_read_the").to_string(),
            ],
            Some(Err(e)) => vec![e.clone()],
            Some(Ok(heat)) => {
                let r = &heat.reference;
                let mut lines = vec![ui_text::tr!(
                    "post_processing.high_speed.reference_freestream_mach_m_s_k",
                    mach = format!("{:.2}", r.mach),
                    speed_m_s = format!("{:.1}", r.speed_m_s),
                    t_inf_k = format!("{:.1}", r.t_inf_k),
                    density_kg_m3 = format!("{:.4}", r.density_kg_m3),
                    cp_j_kg_k = format!("{:.0}", r.cp_j_kg_k),
                    t_adiabatic_k = format!("{:.1}", r.t_adiabatic_k),
                    recovery_factor = format!("{:.3}", r.recovery_factor),
                    else_value = if r.turbulent { "turbulent" } else { "laminar" },
                    prandtl = format!("{:.2}", r.prandtl),
                    else_value2 = if r.prandtl_assumed {
                        ui_text::tr!("post_processing.high_speed.assumed")
                    } else {
                        ""
                    }
                )];
                let Some(mesh) = self.poly_mesh.as_ref() else {
                    return lines;
                };
                for patch in &heat.patches {
                    let areas = heat.areas(mesh, patch);
                    let st = match (
                        patch.min_stanton(),
                        patch.mean_stanton(&areas),
                        patch.max_stanton(),
                    ) {
                        (Some(lo), Some(mean), Some(hi)) => {
                            ui_text::tr!(
                                "post_processing.high_speed.stanton",
                                lo = short(lo),
                                mean = short(mean),
                                hi = short(hi)
                            )
                        }
                        _ => {
                            ui_text::tr!("post_processing.high_speed.no_stanton_number_the_wall_is")
                                .to_string()
                        }
                    };
                    let net = patch.net_into_wall_w(&areas);
                    lines.push(ui_text::tr!(
                        "post_processing.high_speed.heat_flux_w_m_min_mean",
                        patch = patch.patch,
                        min_flux_magnitude = short(patch.min_flux_magnitude()),
                        areas = short(patch.mean_flux_magnitude(&areas)),
                        max_flux_magnitude = short(patch.max_flux_magnitude()),
                        st = st,
                        net = short(net.abs()),
                        tr = if net >= 0.0 {
                            ui_text::tr!("post_processing.high_speed.into_the_wall")
                        } else {
                            ui_text::tr!("post_processing.high_speed.out_of_the_wall")
                        }
                    ));
                }
                lines
            }
        }
    }

    /// The shock section's line: its position and strength, or why there is none.
    pub fn shock_line(&self) -> Option<String> {
        match self.high_speed.shock()? {
            Err(e) => Some(e.clone()),
            Ok(s) => Some(ui_text::tr!(
                "post_processing.high_speed.shock_triangles_area_m_centre_m",
                triangles = s.triangles.len(),
                area_m2 = short(s.area_m2),
                centroid = short(s.centroid[0]),
                centroid2 = short(s.centroid[1]),
                centroid3 = short(s.centroid[2]),
                angle_deg = format!("{:.1}", s.angle_deg),
                mean_pressure_ratio = format!("{:.2}", s.mean_pressure_ratio),
                max_pressure_ratio = format!("{:.2}", s.max_pressure_ratio)
            )),
        }
    }

    /// The shock sheet's triangle edges as outlines for the viewport, in the shock colours: a
    /// 2D case's shock is a sheet one cell deep, which is a hair line seen face on. At most
    /// 6,000 triangles are outlined (an even sample).
    pub fn shock_outlines(&self) -> Vec<(Vec<[f32; 3]>, egui::Color32)> {
        let Some(shock) = self.high_speed.shock_triangles() else {
            return Vec::new();
        };
        let hi = shock.max_pressure_ratio.max(1.0 + 1e-9);
        let stride = shock.triangles.len().div_ceil(6000).max(1);
        shock
            .triangles
            .iter()
            .step_by(stride)
            .map(|t| {
                let t01 = ((t.pressure_ratio - 1.0) / (hi - 1.0)).clamp(0.0, 1.0) as f32;
                let [r, g, b] = shock_colour(t01);
                let colour = egui::Color32::from_rgb(
                    (r * 255.0) as u8,
                    (g * 255.0) as u8,
                    (b * 255.0) as u8,
                );
                let p = |i: usize| t.points[i].map(|c| c as f32);
                (vec![p(0), p(1), p(2), p(0)], colour)
            })
            .collect()
    }

    /// The wall values as coloured lines along the wall, for a 2D or axisymmetric case: its
    /// wall is a ribbon one cell deep, nearly invisible seen from the side, so each wall face
    /// also gets a line along its middle in the face's colour. Empty for a 3D case.
    pub fn wall_outlines(&self) -> Vec<(Vec<[f32; 3]>, egui::Color32)> {
        let (Some((heat, q)), Some(mesh)) = (self.high_speed.painted(), self.poly_mesh.as_ref())
        else {
            return Vec::new();
        };
        if !flat_face_flags(mesh).iter().any(|f| *f) {
            return Vec::new();
        }
        let mut lines = Vec::new();
        for patch in &heat.patches {
            for i in 0..patch.flux_w_m2.len() {
                let Some(face) = mesh.boundary_faces.get(patch.first_face + i) else {
                    continue;
                };
                let [a, b, c, d] = face.vertices[..] else {
                    continue;
                };
                let p = |v: usize| mesh.points[v];
                let mid = |u: usize, v: usize| {
                    let (u, v) = (p(u), p(v));
                    [
                        (u[0] + v[0]) / 2.0,
                        (u[1] + v[1]) / 2.0,
                        (u[2] + v[2]) / 2.0,
                    ]
                };
                // The two ways to cut the quad into a line: the longer one runs along the wall.
                let (l1, l2) = ((mid(a, b), mid(d, c)), (mid(b, c), mid(a, d)));
                let len = |l: &([f64; 3], [f64; 3])| {
                    (0..3).map(|k| (l.0[k] - l.1[k]).powi(2)).sum::<f64>()
                };
                let line = if len(&l1) >= len(&l2) { l1 } else { l2 };
                let Some((lo, hi)) = heat.range(q) else {
                    continue;
                };
                let Some(v) = heat.face_value(patch.first_face + i, q) else {
                    continue;
                };
                let t = if hi > lo {
                    ((v - lo) / (hi - lo)) as f32
                } else {
                    0.5
                };
                let [r, g, bl] = self.colour_map.sample(t);
                let colour = egui::Color32::from_rgb(
                    (r * 255.0) as u8,
                    (g * 255.0) as u8,
                    (bl * 255.0) as u8,
                );
                let f = |x: [f64; 3]| x.map(|c| c as f32);
                lines.push((vec![f(line.0), f(line.1)], colour));
            }
        }
        lines
    }

    /// Every outline the view draws over the surface: the wall lines and the shock.
    pub fn view_outlines(&self) -> Vec<(Vec<[f32; 3]>, egui::Color32)> {
        let mut out = self.wall_outlines();
        out.extend(self.shock_outlines());
        out
    }

    /// The Wall heat and Shock controls.
    pub fn render_high_speed(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut quantity = self.high_speed.wall_quantity;
        let mut flux = quantity == Some(WallHeatQuantity::HeatFlux);
        let mut stanton = quantity == Some(WallHeatQuantity::Stanton);
        if ui
            .checkbox(&mut flux, COLOUR_WALLS_BY_FLUX_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.high_speed.colour_the_walls_by_the_heat"
            ))
            .changed()
        {
            quantity = flux.then_some(WallHeatQuantity::HeatFlux);
            changed = true;
        }
        if ui
            .checkbox(&mut stanton, COLOUR_WALLS_BY_STANTON_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.high_speed.colour_the_walls_by_stanton_number"
            ))
            .changed()
        {
            quantity = stanton.then_some(WallHeatQuantity::Stanton);
            changed = true;
        }
        self.high_speed.wall_quantity = quantity;
        for line in self.wall_heat_lines() {
            ui.label(line);
        }
        ui.separator();
        changed |= ui
            .checkbox(&mut self.high_speed.show_shock, SHOW_SHOCK_LABEL)
            .on_hover_text(ui_text::tr!(
                "post_processing.high_speed.draw_where_shocks_sit_in_the"
            ))
            .changed();
        if self.high_speed.show_shock {
            ui.horizontal(|ui| {
                let l = ui.label(ui_text::tr!("post_processing.high_speed.shock_threshold"));
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.high_speed.shock_threshold_text)
                            .hint_text("0.2")
                            .desired_width(60.0),
                    )
                    .on_hover_text(ui_text::tr!(
                        "post_processing.high_speed.set_how_sharp_a_jump_counts"
                    ));
                let edited = edit.changed();
                edit.labelled_by(l.id);
                if edited {
                    self.high_speed.shock_key = None;
                    changed = true;
                }
                if let Err(e) = self.shock_threshold() {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
            if let Some(line) = self.shock_line() {
                ui.label(line);
            }
            ui.label(ui_text::tr!(
                "post_processing.high_speed.the_shock_is_where_the_flow"
            ));
        }
        if changed {
            self.refresh_view();
        }
    }
}

/// One flag per boundary face: `true` when it lies on an `empty` or `wedge` patch.
pub(super) fn flat_face_flags(mesh: &post_processing::poly_mesh::PolyMesh) -> Vec<bool> {
    let mut flags = vec![false; mesh.boundary_faces.len()];
    for patch in mesh
        .patches
        .iter()
        .filter(|p| matches!(p.patch_type.as_str(), "empty" | "wedge"))
    {
        for f in flags.iter_mut().skip(patch.first).take(patch.count) {
            *f = true;
        }
    }
    flags
}

/// The colour of a shock triangle: yellow (weak) to magenta (strong), `t` from 0 to 1. A scale
/// of its own, so the shock stands out from the field colours under it.
pub(super) fn shock_colour(t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [1.0, 0.92 - 0.82 * t, 0.15 + 0.65 * t]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The folder holding the real solved cases (`wedge`, `plate`, `plume`), set by the opt-in
    /// runs: `ORION_REAL_ADV_CASES=/tmp/cases cargo test -p app --lib -- real_adv --ignored
    /// --nocapture`. The cases are written by `orion wedge-shock`, `hypersonic-plate` and
    /// `nozzle-case --plume-length 8` and solved with OpenFOAM v2406.
    fn real_case(name: &str) -> Option<std::path::PathBuf> {
        let dir = Path::new(&std::env::var_os("ORION_REAL_ADV_CASES")?).join(name);
        dir.is_dir().then_some(dir)
    }

    fn open(dir: &Path) -> PostProcessing {
        let mut screen = PostProcessing::default();
        screen.open(
            dir,
            "real",
            super::super::RunSignal::NoRecord,
            std::time::Instant::now(),
        );
        screen.wait_for_load();
        assert_eq!(
            screen.state,
            super::super::ScreenState::Populated,
            "{:?}",
            screen.error
        );
        screen
    }

    /// An incompressible case (the reference grid has no `T`, no gas, no `wallHeatFlux`): each
    /// view says in text what is missing and what to do, and nothing is painted.
    #[test]
    fn adv_high_speed_views_name_what_is_missing_in_a_case_without_heat_or_gas() {
        let dir = std::env::temp_dir().join(format!("orion-high-speed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        super::super::fixtures::write_grid_case(
            &dir,
            "simpleFoam",
            "[0 2 -2 0 0 0 0]",
            |_| 1.0,
            |_| [1.0, 0.0, 0.0],
        );
        let mut screen = open(&dir);
        // Off: nothing is computed and the section invites the user in.
        assert!(screen.high_speed.wall().is_none());
        assert!(screen.wall_heat_lines()[0].contains("Tick a colouring"));
        assert!(screen.shock_line().is_none());
        screen.high_speed.wall_quantity = Some(WallHeatQuantity::HeatFlux);
        screen.high_speed.show_shock = true;
        screen.refresh_view();
        let lines = screen.wall_heat_lines();
        assert!(
            lines[0].contains("no 0/T file") || lines[0].contains("temperature"),
            "{lines:?}"
        );
        let shock = screen.shock_line().expect("a shock line");
        assert!(shock.contains("temperature T"), "{shock}");
        // Nothing is painted and the legend is the field's own.
        assert!(screen.wall_heat_legend().is_none());
        assert!(screen.view_outlines().is_empty());
        let (mesh, colours) = screen.boundary_surface().expect("the surface");
        assert_eq!(mesh.triangles.len(), colours.len());
        // A threshold that is not a number is named next to the field.
        screen.high_speed.shock_threshold_text = "lots".into();
        assert!(screen
            .shock_threshold()
            .unwrap_err()
            .contains("above 0 and below 1"));
        // Switching both off clears the results.
        screen.high_speed.wall_quantity = None;
        screen.high_speed.show_shock = false;
        screen.refresh_view();
        assert!(screen.high_speed.wall().is_none() && screen.high_speed.shock().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "needs a solved OpenFOAM v2406 wedge case: ORION_REAL_ADV_CASES"]
    fn real_adv_06_the_wedge_shock_surface_is_found_by_the_screen() {
        let dir = real_case("wedge").expect("ORION_REAL_ADV_CASES/wedge");
        let mut screen = open(&dir);
        screen.high_speed.show_shock = true;
        screen.refresh_view();
        let line = screen.shock_line().expect("a shock line");
        println!("{line}");
        let Some(Ok(shock)) = screen.high_speed.shock() else {
            panic!("{line}");
        };
        let (beta, ratio) = meshing::wedge_shock::WedgeSpec::default().theory().unwrap();
        println!(
            "theory: angle {beta:.2} deg, pressure ratio {ratio:.3}; found: angle {:.2} deg, mean ratio {:.3}, {} triangles",
            shock.angle_deg,
            shock.mean_pressure_ratio,
            shock.triangles.len()
        );
        let mut bins = std::collections::BTreeMap::new();
        for t in &shock.triangles {
            let x = (t.points[0][0] * 100.0).floor() as i32; // cm along x
            let e = bins.entry(x).or_insert((0.0, 0.0, 0));
            e.0 += t.angle_deg * t.area_m2;
            e.1 += t.area_m2;
            e.2 += 1;
        }
        for (x, (a, area, n)) in &bins {
            println!("x {x:>3} cm: {n:>5} triangles, angle {:.2}", a / area);
        }
        assert!(
            (shock.angle_deg - beta).abs() < 1.0,
            "angle {} against {beta}",
            shock.angle_deg
        );
        // The surface is in the viewport mesh: the walls plus the sheet.
        let (mesh, colours) = screen.boundary_surface().expect("the surface");
        assert_eq!(mesh.triangles.len(), colours.len());
        assert!(mesh.triangles.len() >= shock.triangles.len());
    }

    #[test]
    #[ignore = "needs a solved OpenFOAM v2406 plate case: ORION_REAL_ADV_CASES"]
    fn real_adv_04_the_plate_heat_flux_is_painted_on_the_wall() {
        let dir = real_case("plate").expect("ORION_REAL_ADV_CASES/plate");
        let mut screen = open(&dir);
        screen.high_speed.wall_quantity = Some(WallHeatQuantity::HeatFlux);
        screen.refresh_view();
        for line in screen.wall_heat_lines() {
            println!("{line}");
        }
        let Some(Ok(heat)) = screen.high_speed.wall() else {
            panic!("{:?}", screen.wall_heat_lines());
        };
        let plate = heat
            .patches
            .iter()
            .find(|p| p.patch == "plate")
            .expect("plate");
        assert!(plate.flux_w_m2.len() > 100);
        assert!(plate.max_stanton().is_some());
        let (lo, hi) = heat.range(WallHeatQuantity::HeatFlux).unwrap();
        println!("heat flux range {lo:.0} to {hi:.0} W/m2");
        assert!(hi > lo && lo > 0.0);
        // Painted: wall faces are coloured by their value, the other patches grey.
        let (mesh, colours) = screen.boundary_surface().expect("the surface");
        assert_eq!(mesh.triangles.len(), colours.len());
        let distinct: std::collections::BTreeSet<[u32; 3]> = colours
            .iter()
            .map(|c| [c[0].to_bits(), c[1].to_bits(), c[2].to_bits()])
            .collect();
        assert!(distinct.len() > 20, "{} colours", distinct.len());
        let bar = screen.colour_bar().expect("a colour bar");
        assert!(bar.title.contains("heat flux"));
    }

    /// Pictures of the three real cases as the 3D view draws them, for looking at (opt-in:
    /// `ORION_REAL_ADV_SHOTS=<folder>` as well). Each picture is checked for what it must hold:
    /// more than one colour band on the surface, not a blank view.
    #[test]
    #[ignore = "needs solved OpenFOAM v2406 cases and a Vulkan adapter (lavapipe)"]
    fn real_adv_the_three_views_are_drawn() {
        let Some(out) = std::env::var_os("ORION_REAL_ADV_SHOTS").map(std::path::PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&out).unwrap();
        let save = |name: &str, view: &mut crate::viewport::MeshViewport, yaw: f32, pitch: f32| {
            let image = view.render_image(yaw, pitch).expect("a Vulkan adapter");
            let bg = image.pixels[0];
            let drawn = image.pixels.iter().filter(|p| **p != bg).count();
            let colours: std::collections::HashSet<[u8; 4]> =
                image.pixels.iter().map(|p| p.to_array()).collect();
            println!("{name}: {drawn} drawn pixels, {} colours", colours.len());
            std::fs::write(
                out.join(format!("{name}.png")),
                super::super::encode_png(&image).unwrap(),
            )
            .unwrap();
            assert!(drawn > 2000 && colours.len() >= 4, "{name} is blank");
        };
        // ADV-06: the wedge, its shock sheet over the ramp wall.
        if let Some(dir) = real_case("wedge") {
            let mut screen = open(&dir);
            screen.high_speed.show_shock = true;
            screen.refresh_view();
            let (mesh, colours) = screen.boundary_surface().unwrap();
            let mut view = crate::viewport::MeshViewport::new();
            view.set_colored_mesh(&mesh, &colours);
            view.set_outlines(screen.view_outlines());
            save("adv-06-wedge-shock", &mut view, 0.25, 0.2);
        }
        // ADV-04: the plate, heat flux on the wall.
        if let Some(dir) = real_case("plate") {
            let mut screen = open(&dir);
            screen.high_speed.wall_quantity = Some(WallHeatQuantity::HeatFlux);
            screen.refresh_view();
            let (mesh, colours) = screen.boundary_surface().unwrap();
            let mut view = crate::viewport::MeshViewport::new();
            view.set_colored_mesh(&mesh, &colours);
            view.set_outlines(screen.view_outlines());
            save("adv-04-plate-heat-flux", &mut view, 0.25, -0.9);
            screen.high_speed.wall_quantity = Some(WallHeatQuantity::Stanton);
            screen.refresh_view();
            let (mesh, colours) = screen.boundary_surface().unwrap();
            view.set_colored_mesh(&mesh, &colours);
            view.set_outlines(screen.view_outlines());
            save("adv-04-plate-stanton", &mut view, 0.25, -0.9);
        }
        // ADV-11: the nozzle and its plume, coloured by speed, then with the jet's shocks.
        if let Some(dir) = real_case("plume4").or_else(|| real_case("plume20")) {
            let mut screen = open(&dir);
            screen.color_field = "U".to_string();
            screen.refresh_view();
            let (mesh, colours) = screen.boundary_surface().unwrap();
            let mut view = crate::viewport::MeshViewport::new();
            view.set_colored_mesh(&mesh, &colours);
            save("adv-11-plume-speed", &mut view, 0.15, 0.25);
            screen.high_speed.show_shock = true;
            // The barrel shocks are weaker than the nozzle's own gradients: a lower threshold.
            screen.high_speed.shock_threshold_text = "0.03".into();
            screen.refresh_view();
            println!("{:?}", screen.shock_line());
            let (mesh, colours) = screen.boundary_surface().unwrap();
            view.set_colored_mesh(&mesh, &colours);
            view.set_outlines(screen.view_outlines());
            save("adv-11-plume-shocks", &mut view, 0.25, 0.2);
        }
    }
}
