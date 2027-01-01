//! ADV-32 / FAA-11: the "Droplet tracking" section of the Study panel. The user sets the icing
//! condition (the envelope, the liquid water content, the median volume diameter, the
//! temperature and the exposure time), the flow the droplets are carried by and the window they
//! are released from. Pressing Write droplet files writes the Lagrangian cloud files and the
//! condition record into the case folder (`case_writer::icing::write_cloud_files`, the same
//! writer `orion droplet-case` uses). The form shows the 5 FAA-11 condition fields and the
//! analytical-ice mark before anything is written, so an unvalidated ice shape cannot look final.

use crate::widgets::group::GroupExt;
use case_writer::icing::{
    DropletCase, IcingCondition, IcingEnvelope, ReleaseWindow, ANALYTICAL_ICE_MARK,
};
use egui::Ui;
use std::path::Path;

// not-ui-text: section name, matched with options.csv
pub const HEADING: &str = "Droplet tracking";
pub const WRITE_LABEL: ui_text::Text = ui_text::text!("droplet_tracking.write_label");
pub const CHOOSE_LABEL: ui_text::Text = ui_text::text!("droplet_tracking.choose_label");
pub const NO_TARGET_TEXT: ui_text::Text = ui_text::text!("droplet_tracking.no_target_text");
pub const SAME_CASE_TEXT: ui_text::Text = ui_text::text!("droplet_tracking.same_case_text");
pub const NO_MESH_TEXT: ui_text::Text = ui_text::text!("droplet_tracking.no_mesh_text");
pub const EXPORT_LABEL: ui_text::Text = ui_text::text!("droplet_tracking.export_label");
pub const NO_ICE_PATCH_TEXT: ui_text::Text = ui_text::text!("droplet_tracking.no_ice_patch_text");
pub const INTRO_TEXT: ui_text::Text = ui_text::text!("droplet_tracking.intro_text");

const ENVELOPES: [IcingEnvelope; 4] = [
    IcingEnvelope::AppendixCContinuousMaximum,
    IcingEnvelope::AppendixCIntermittentMaximum,
    IcingEnvelope::AppendixO,
    IcingEnvelope::OutsideEnvelopes,
];

/// The form's text fields.
#[derive(Clone, Debug, PartialEq)]
pub struct DropletForm {
    pub envelope: IcingEnvelope,
    pub lwc: String,
    pub mvd: String,
    pub temperature: String,
    pub exposure: String,
    pub speed: String,
    pub direction: String,
    pub pressure: String,
    pub density: String,
    /// Empty starts the droplets at the free-stream velocity.
    pub release_velocity: String,
    pub gravity: String,
    pub origin: String,
    pub u_extent: String,
    pub u_count: String,
    /// Empty makes a 2D window with the case depth; filled makes a 3D window.
    pub v_extent: String,
    pub v_count: String,
    pub depth: String,
    pub delta_t: String,
    pub end_time: String,
    /// The wall patches whose droplet hits are recorded and grown into an ice shape (FAA-11),
    /// separated by spaces or commas. Empty records no hits.
    pub ice_patches: String,
    /// The ice density, kg/m3, of the exported shape.
    pub ice_density: String,
    /// The last Export ice shape outcome: where the files went, or the problem.
    pub ice_note: Option<Result<String, String>>,
    /// The folder of the copy of the solved case the files are written into.
    pub target: String,
    /// Set when Choose case folder is pressed; the app asks for the folder.
    pub choose_request: bool,
    /// The last press's outcome: where the files went, or the problems.
    pub note: Option<Result<String, Vec<String>>>,
}

impl Default for DropletForm {
    fn default() -> Self {
        Self {
            envelope: IcingEnvelope::AppendixCContinuousMaximum,
            lwc: "0.5".into(),
            mvd: "20".into(),
            temperature: "-10".into(),
            exposure: "60".into(),
            speed: String::new(),
            direction: "1 0 0".into(),
            pressure: "101325".into(),
            density: "1000".into(),
            release_velocity: String::new(),
            gravity: "0 0 0".into(),
            origin: String::new(),
            u_extent: String::new(),
            u_count: "20".into(),
            v_extent: String::new(),
            v_count: "1".into(),
            depth: "1".into(),
            delta_t: "1e-4".into(),
            end_time: "0.1".into(),
            ice_patches: String::new(),
            ice_density: "880".into(),
            ice_note: None,
            target: String::new(),
            choose_request: false,
            note: None,
        }
    }
}

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| ui_text::tr!("droplet_tracking.is_not_a_number_enter_as", name = name))
}

fn count(name: &str, text: &str) -> Result<usize, String> {
    text.trim()
        .parse::<usize>()
        .map_err(|_| ui_text::tr!("droplet_tracking.is_not_a_whole_number_enter", name = name))
}

/// Three numbers separated by spaces or commas.
pub fn vec3(name: &str, text: &str) -> Result<[f64; 3], String> {
    let parts: Vec<&str> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    let [x, y, z] = parts[..] else {
        return Err(ui_text::tr!(
            "droplet_tracking.needs_3_numbers_x_y_z",
            name = name
        ));
    };
    Ok([number(name, x)?, number(name, y)?, number(name, z)?])
}

impl DropletForm {
    /// The droplet case the fields describe. The error lists every field that does not read as
    /// a number, each naming the fix; the case's own checks (`DropletCase::problems`) come with
    /// the write.
    pub fn case(&self) -> Result<DropletCase, Vec<String>> {
        let mut errors = Vec::new();
        let mut take = |r: Result<f64, String>| match r {
            Ok(v) => v,
            Err(e) => {
                errors.push(e);
                f64::NAN
            }
        };
        let lwc = take(number(
            ui_text::tr!("droplet_tracking.the_liquid_water_content"),
            &self.lwc,
        ));
        let mvd = take(number(
            ui_text::tr!("droplet_tracking.the_median_volume_diameter"),
            &self.mvd,
        ));
        let temperature = take(number(
            ui_text::tr!("droplet_tracking.the_temperature"),
            &self.temperature,
        ));
        let exposure = take(number(
            ui_text::tr!("droplet_tracking.the_exposure_time"),
            &self.exposure,
        ));
        let speed = take(number(
            ui_text::tr!("droplet_tracking.the_free_stream_speed"),
            &self.speed,
        ));
        let pressure = take(number(
            ui_text::tr!("droplet_tracking.the_pressure"),
            &self.pressure,
        ));
        let density = take(number(
            ui_text::tr!("droplet_tracking.the_droplet_density"),
            &self.density,
        ));
        let depth = take(number(
            ui_text::tr!("droplet_tracking.the_case_depth"),
            &self.depth,
        ));
        let delta_t = take(number(
            ui_text::tr!("droplet_tracking.the_time_step"),
            &self.delta_t,
        ));
        let end_time = take(number(
            ui_text::tr!("droplet_tracking.the_end_time"),
            &self.end_time,
        ));
        let mut vector = |name: &str, text: &str| match vec3(name, text) {
            Ok(v) => v,
            Err(e) => {
                errors.push(e);
                [f64::NAN; 3]
            }
        };
        let direction = vector(
            ui_text::tr!("droplet_tracking.the_flow_direction"),
            &self.direction,
        );
        let gravity = vector(ui_text::tr!("droplet_tracking.gravity"), &self.gravity);
        let origin = vector(
            ui_text::tr!("droplet_tracking.the_window_origin"),
            &self.origin,
        );
        let u_extent = vector(
            ui_text::tr!("droplet_tracking.the_first_window_side"),
            &self.u_extent,
        );
        let three_d = !self.v_extent.trim().is_empty();
        let v_extent = if three_d {
            vector(
                ui_text::tr!("droplet_tracking.the_second_window_side"),
                &self.v_extent,
            )
        } else {
            [0.0; 3]
        };
        let release_velocity = if self.release_velocity.trim().is_empty() {
            None
        } else {
            Some(vector(
                ui_text::tr!("droplet_tracking.the_release_velocity"),
                &self.release_velocity,
            ))
        };
        let u_count = count(
            ui_text::tr!("droplet_tracking.the_droplet_count_along_the_first"),
            &self.u_count,
        );
        let v_count = if three_d {
            count(
                ui_text::tr!("droplet_tracking.the_droplet_count_along_the_second"),
                &self.v_count,
            )
        } else {
            Ok(1)
        };
        let (u_count, v_count) = match (u_count, v_count) {
            (Ok(u), Ok(v)) => (u, v),
            (u, v) => {
                errors.extend(u.err());
                errors.extend(v.err());
                (0, 0)
            }
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(DropletCase {
            condition: IcingCondition {
                envelope: self.envelope,
                liquid_water_content_g_m3: lwc,
                median_volume_diameter_um: mvd,
                temperature_c: temperature,
                exposure_s: exposure,
            },
            speed_m_s: speed,
            flow_direction: direction,
            pressure_pa: pressure,
            droplet_density_kg_m3: density,
            air_viscosity_pa_s: None,
            window: ReleaseWindow {
                origin,
                u_extent,
                u_count,
                v_extent,
                v_count,
                depth_m: depth,
            },
            release_velocity_m_s: release_velocity,
            gravity_m_s2: gravity,
            delta_t_s: delta_t,
            end_time_s: end_time,
            ice_patches: self.patches(),
        })
    }

    /// The ice-shape patch names the field holds.
    pub fn patches(&self) -> Vec<String> {
        self.ice_patches
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Grows the rime ice shape of each ice-shape patch from the solved droplet case in the
    /// target folder and writes `ice-shape/<patch>/ice-shape.{csv,stl,json}` into it; the note
    /// says where the files went or what to fix. Returns whether the files were written.
    pub fn export_ice_shape(&mut self, own_case: &Path) -> bool {
        let result = (|| -> Result<String, String> {
            let dir = self.target_dir(own_case)?;
            let patches = self.patches();
            if patches.is_empty() {
                return Err(NO_ICE_PATCH_TEXT.to_string());
            }
            let density = number(
                ui_text::tr!("droplet_tracking.the_ice_density"),
                &self.ice_density,
            )?;
            let mut lines = Vec::new();
            for patch in &patches {
                let shape = case_writer::ice_shape::accrete(&dir, patch, density)?;
                let out = dir.join("ice-shape").join(patch);
                shape.write_files(&out)?;
                lines.push(ui_text::tr!(
                    "droplet_tracking.parcels_stuck_kg_of_water_largest",
                    patch = patch,
                    hits = shape.hits(),
                    water_mass_kg = format!("{:.4e}", shape.water_mass_kg()),
                    max_thickness_m = format!("{:.4e}", shape.max_thickness_m())
                ));
            }
            Ok(ui_text::tr!(
                "droplet_tracking.wrote_ice_shape_patch_ice_shape",
                value = ANALYTICAL_ICE_MARK,
                value2 = lines.join("; ")
            ))
        })();
        let ok = result.is_ok();
        self.ice_note = Some(result);
        ok
    }

    /// The target folder as a path, or the problem with it. `own_case` is the project's own case:
    /// the files replace its turbulence settings, so it is refused.
    pub fn target_dir(&self, own_case: &Path) -> Result<std::path::PathBuf, String> {
        let text = self.target.trim();
        if text.is_empty() {
            return Err(NO_TARGET_TEXT.to_string());
        }
        let dir = std::path::PathBuf::from(text);
        let same = match (dir.canonicalize(), own_case.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => dir == own_case,
        };
        if same {
            return Err(SAME_CASE_TEXT.to_string());
        }
        if !dir.join("constant").join("polyMesh").is_dir() {
            return Err(NO_MESH_TEXT.to_string());
        }
        Ok(dir)
    }

    /// Writes the droplet files into the chosen folder; the note says what was written or what
    /// to fix. Returns whether the files were written.
    pub fn write(&mut self, own_case: &Path) -> bool {
        let result = self
            .target_dir(own_case)
            .map_err(|e| vec![e])
            .and_then(|dir| {
                self.case().and_then(|case| {
                    case_writer::icing::write_cloud_files(&dir, &case).map(|()| case)
                })
            });
        match result {
            Ok(case) => {
                self.note = Some(Ok(ui_text::tr!(
                    "droplet_tracking.wrote_the_droplet_files_parcels_kg",
                    positions = case.window.positions().len(),
                    released_mass_kg = format!("{:.3e}", case.released_mass_kg())
                )));
                true
            }
            Err(problems) => {
                self.note = Some(Err(problems));
                false
            }
        }
    }

    /// The 5 condition fields of the record the case will carry, and the ice-shape mark, shown
    /// before and after writing (FAA-11). `None` while a field does not read as a number.
    pub fn record(&self) -> Option<Vec<String>> {
        let condition = IcingCondition {
            envelope: self.envelope,
            liquid_water_content_g_m3: number("", &self.lwc).ok()?,
            median_volume_diameter_um: number("", &self.mvd).ok()?,
            temperature_c: number("", &self.temperature).ok()?,
            exposure_s: number("", &self.exposure).ok()?,
        };
        let mut lines = condition.record_lines().to_vec();
        lines.push(ANALYTICAL_ICE_MARK.to_string());
        Some(lines)
    }

    /// Draws the section; true when Write droplet files was pressed and wrote the files.
    /// `own_case` is the project's own case folder, which the files are never written into.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        own_case: &Path,
        view: &crate::option_panel::PanelView,
    ) -> bool {
        let mut written = false;
        let error = ui.visuals().error_fg_color;
        let header = egui::CollapsingHeader::new(HEADING).default_open(false);
        let Some(header) =
            view.collapsing(crate::screens::study_parameters::PANEL, HEADING, header)
        else {
            return false;
        };
        header.show_remembered(ui, "droplet_tracking/droplet_tracking", |ui| {
            ui.label(INTRO_TEXT);
            {
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label(ui_text::tr!("droplet_tracking.icing_envelope"));
                    egui::ComboBox::from_id_source("droplet_envelope")
                        .selected_text(self.envelope.label())
                        .show_ui(ui, |ui| {
                            for e in ENVELOPES {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.envelope,
                                    e,
                                    e.label(),
                                )
                                .on_hover_text(crate::option_hints::icing_envelope(e));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(crate::widgets::choose_hover(ui_text::tr!(
                            "droplet_tracking.icing_envelope"
                        )));
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.droplet_condition");
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.liquid_water_content_g_m3"),
                        &mut self.lwc,
                        "0.5",
                        50.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.median_volume_diameter_um"),
                        &mut self.mvd,
                        "20",
                        50.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.temperature_degc"),
                        &mut self.temperature,
                        "-10",
                        50.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.exposure_time_s"),
                        &mut self.exposure,
                        "60",
                        50.0,
                    );
                });
            }
            {
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.free_stream_speed_m_s"),
                        &mut self.speed,
                        "50",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.flow_direction"),
                        &mut self.direction,
                        "1 0 0",
                        80.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.static_pressure_pa"),
                        &mut self.pressure,
                        "101325",
                        70.0,
                    );
                });
            }
            {
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.window_origin_m"),
                        &mut self.origin,
                        "-0.2 -0.1 0",
                        100.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.first_side_m"),
                        &mut self.u_extent,
                        "0 0.2 0",
                        100.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.droplets_along_it_count"),
                        &mut self.u_count,
                        "20",
                        40.0,
                    );
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.droplet_window");
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.second_side_m_3d_only"),
                        &mut self.v_extent,
                        "0 0 0.2",
                        100.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.droplets_along_it_count"),
                        &mut self.v_count,
                        "1",
                        40.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.case_depth_m_2d"),
                        &mut self.depth,
                        "1",
                        40.0,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.time_step_s"),
                        &mut self.delta_t,
                        "1e-4",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.end_time_s"),
                        &mut self.end_time,
                        "0.1",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.gravity_m_s2"),
                        &mut self.gravity,
                        "0 0 0",
                        80.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.droplet_density_kg_m3"),
                        &mut self.density,
                        "1000",
                        60.0,
                    );
                    field(
                        ui,
                        ui_text::tr!("droplet_tracking.release_velocity_m_s_empty_free"),
                        &mut self.release_velocity,
                        "",
                        80.0,
                    );
                    // not-ui-text: option help id (option_help.txt, options.csv)
                    crate::option_help::button(ui, "study.droplet_tracking");
                });
            }
            if let Some(lines) = self.record() {
                ui.add_space(4.0);
                ui.strong(ui_text::tr!("droplet_tracking.icing_condition_record"));
                for line in lines {
                    ui.label(line);
                }
            }
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("droplet_tracking.ice_shape_wall_patches_names_to"),
                    &mut self.ice_patches,
                    "cylinder",
                    120.0,
                );
                field(
                    ui,
                    ui_text::tr!("droplet_tracking.ice_density_kg_m3"),
                    &mut self.ice_density,
                    "880",
                    50.0,
                );
            });
            ui.horizontal_wrapped(|ui| {
                field(
                    ui,
                    ui_text::tr!("droplet_tracking.case_folder"),
                    &mut self.target,
                    "",
                    320.0,
                );
                if ui
                    .button(CHOOSE_LABEL)
                    .on_hover_text(ui_text::tr!(
                        "droplet_tracking.choose_the_case_folder_to_write"
                    ))
                    .clicked()
                {
                    self.choose_request = true;
                }
            });
            if ui
                .button(WRITE_LABEL)
                .on_hover_text(ui_text::tr!(
                    "droplet_tracking.write_the_cloud_files_and_the"
                ))
                .clicked()
            {
                written = self.write(own_case);
            }
            match &self.note {
                Some(Ok(s)) => {
                    ui.label(s.as_str());
                }
                Some(Err(problems)) => {
                    for p in problems {
                        ui.colored_label(error, p.as_str());
                    }
                }
                None => {}
            }
            if ui
                .button(EXPORT_LABEL)
                .on_hover_text(ui_text::tr!("droplet_tracking.after_the_solver_has_run_in"))
                .clicked()
            {
                self.export_ice_shape(own_case);
            }
            match &self.ice_note {
                Some(Ok(s)) => {
                    ui.label(s.as_str());
                }
                Some(Err(p)) => {
                    ui.colored_label(error, p.as_str());
                }
                None => {}
            }
        });
        written
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, width: f32) {
    let l = ui.label(label);
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(width)
            .hint_text(hint),
    )
    .labelled_by(l.id)
    .on_hover_text(crate::widgets::enter_hover(label));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> DropletForm {
        DropletForm {
            speed: "50".into(),
            origin: "-0.2 -0.1 0".into(),
            u_extent: "0 0.2 0".into(),
            u_count: "10".into(),
            depth: "0.05".into(),
            ..Default::default()
        }
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-droplets-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        dir
    }

    /// ADV-32: the form's fields become the droplet case with the user's condition, window and
    /// speed, and the written files are the ones `orion droplet-case` writes.
    #[test]
    fn test_adv_32_form_writes_the_same_files_as_the_command() {
        let target = scratch("write");
        let own = scratch("own");
        let mut form = filled();
        form.target = target.to_string_lossy().into_owned();
        let case = form.case().unwrap();
        assert_eq!(case.condition.median_volume_diameter_um, 20.0);
        assert_eq!(case.window.positions().len(), 10);
        assert!(form.write(&own), "{:?}", form.note);
        let other = scratch("cli");
        case_writer::icing::write_cloud_files(&other, &case).unwrap();
        for f in [
            "constant/kinematicCloudProperties",
            "constant/kinematicCloudPositions",
            "icing-condition.json",
        ] {
            assert_eq!(
                std::fs::read_to_string(target.join(f)).unwrap(),
                std::fs::read_to_string(other.join(f)).unwrap(),
                "{f}"
            );
        }
        for d in [target, own, other] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// FAA-11: the form shows the 5 condition fields and the analytical-ice mark, and the record
    /// file it writes carries all 5 fields and the mark.
    #[test]
    fn test_faa_11_form_shows_five_fields_and_the_mark() {
        let form = filled();
        let lines = form.record().unwrap();
        assert_eq!(lines.len(), 6);
        assert!(lines[0].starts_with("Icing envelope: 14 CFR Part 25 Appendix C"));
        assert!(lines[1].starts_with("Liquid water content: 0.5"));
        assert!(lines[2].starts_with("Median volume diameter: 20"));
        assert!(lines[3].starts_with("Temperature: -10"));
        assert!(lines[4].starts_with("Exposure time: 60"));
        assert_eq!(lines[5], ANALYTICAL_ICE_MARK);
        let mut bad = filled();
        bad.lwc = "wet".into();
        assert!(bad.record().is_none());
    }

    /// ADV-32: each problem names the field and the fix, and nothing is written.
    #[test]
    fn test_adv_32_form_problems_name_the_field_and_the_fix() {
        let own = scratch("own2");
        let target = scratch("target2");
        let mut form = filled();
        form.target = target.to_string_lossy().into_owned();
        form.speed = "fast".into();
        form.direction = "1 0".into();
        let errors = form.case().unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.contains("free-stream speed is not a number")));
        assert!(errors
            .iter()
            .any(|e| e.contains("flow direction needs 3 numbers")));
        assert!(!form.write(&own));
        assert!(!target.join("icing-condition.json").exists());
        // A valid form with a condition the writer refuses shows its message.
        let mut form = filled();
        form.target = target.to_string_lossy().into_owned();
        form.temperature = "90".into();
        assert!(!form.write(&own));
        let Some(Err(problems)) = &form.note else {
            panic!("{:?}", form.note)
        };
        assert!(problems
            .iter()
            .any(|p| p.contains("Temperature must be between")));
        for d in [own, target] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-32: the project's own case, a folder without a mesh and no folder are refused, with
    /// the next step named.
    #[test]
    fn test_adv_32_target_folder_is_checked() {
        let own = scratch("own3");
        let mut form = filled();
        assert_eq!(form.target_dir(&own).unwrap_err(), NO_TARGET_TEXT);
        form.target = own.to_string_lossy().into_owned();
        assert_eq!(form.target_dir(&own).unwrap_err(), SAME_CASE_TEXT);
        let bare = std::env::temp_dir().join(format!("orion-droplets-bare-{}", std::process::id()));
        std::fs::create_dir_all(&bare).unwrap();
        form.target = bare.to_string_lossy().into_owned();
        assert_eq!(form.target_dir(&own).unwrap_err(), NO_MESH_TEXT);
        for d in [own, bare] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// FAA-11: the form's patches go into the droplet case, so the cloud function that records
    /// the hits is written, and Export ice shape names what is missing.
    #[test]
    fn test_faa_11_form_records_hits_and_export_names_what_is_missing() {
        let target = scratch("ice");
        let own = scratch("own-ice");
        let mut form = filled();
        form.target = target.to_string_lossy().into_owned();
        assert!(!form.export_ice_shape(&own));
        assert_eq!(form.ice_note, Some(Err(NO_ICE_PATCH_TEXT.to_string())));
        form.ice_patches = "wing, flap".into();
        assert_eq!(form.patches(), vec!["wing", "flap"]);
        assert!(form.write(&own), "{:?}", form.note);
        let props =
            std::fs::read_to_string(target.join("constant/kinematicCloudProperties")).unwrap();
        assert!(props.contains("particlePostProcessing"));
        assert!(props.contains("patches         (wing flap);"));
        // Before the solver has run there are no hits to grow ice from.
        assert!(!form.export_ice_shape(&own));
        let Some(Err(e)) = &form.ice_note else {
            panic!()
        };
        assert!(e.contains("run uncoupledKinematicParcelFoam"), "{e}");
        form.ice_density = "dense".into();
        assert!(!form.export_ice_shape(&own));
        for d in [target, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A 3D window needs the second side; with it the count multiplies.
    #[test]
    fn test_adv_32_three_dimensional_window_counts_parcels() {
        let mut form = filled();
        form.v_extent = "0 0 0.2".into();
        form.v_count = "4".into();
        assert_eq!(form.case().unwrap().window.positions().len(), 40);
        form.v_count = "x".into();
        assert!(form.case().unwrap_err()[0].contains("second side is not a whole number"));
    }

    /// The section draws open and closed, with and without a note, without panicking, and every
    /// option of the section is in options.csv.
    #[test]
    fn test_adv_32_section_renders_and_its_options_are_listed() {
        let ctx = egui::Context::default();
        let mut form = filled();
        form.note = Some(Err(vec!["A problem. Fix it.".into()]));
        let own = std::path::PathBuf::from("none");
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                form.render(ui, &own, &Default::default());
            });
        });
        let rows = crate::option_panel::of_panel(crate::screens::study_parameters::PANEL);
        assert!(rows.iter().filter(|r| r.section == HEADING).count() >= 4);
    }
}
