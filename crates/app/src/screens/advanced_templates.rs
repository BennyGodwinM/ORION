//! ADV-03 / ADV-09 / ADV-17 / ADV-29 / ADV-30 / ADV-40: the "Advanced physics templates" section
//! of the Study panel. These templates were command-line only (`orion gas-properties`,
//! `pulse-case`, `abl-case`, `heated-plate`, `porous-case`, `venturi-case`). The user picks a
//! template, sets its main inputs, sees what theory predicts before anything is written, writes
//! the same case the command writes (the same `case_writer` function) into a new or empty
//! folder, and after running OpenFOAM there reads the result against the prediction with the
//! same reader the command's `--report` uses.

use case_writer::compressible_bc::OutletKind;
use case_writer::gas_properties::{air_reference, percent_difference, Energy, GasModel};
use egui::Ui;
use std::path::{Path, PathBuf};

pub const HEADING: &str = "Advanced physics templates";
pub const WRITE_LABEL: &str = "Write template case";
pub const READ_LABEL: &str = "Read result";
pub const CHOOSE_LABEL: &str = "Choose template folder…";
pub const INTRO_TEXT: &str = "Write a ready-made check case for an advanced physics model \
    into a new folder. The choices are wind over ground, a porous zone, a heated plate, \
    a pressure pulse, a venturi, and the gas property file for hot air. Run the commands shown \
    in the folder, then read the result against theory.";
pub const NO_TARGET_TEXT: &str = "Choose the folder for the template case (a new or empty \
    folder), then press Write template case.";
pub const SAME_CASE_TEXT: &str = "That is the project's own case. Writing a template there would \
    replace its files. Choose a new or empty folder.";
pub const NOT_EMPTY_TEXT: &str = "That folder already has files that are not this template. \
    Choose a new or empty folder so nothing is overwritten.";
pub const NO_READ_TARGET_TEXT: &str =
    "Choose the folder of the solved template case, then press Read result.";
/// The marker written next to a template case, naming the template, so the same template may be
/// written into its own folder again.
pub const MARKER_FILE: &str = "orion-template.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Abl,
    Porous,
    HeatedPlate,
    Pulse,
    Venturi,
    Gas,
}

impl Template {
    pub const ALL: [Template; 6] = [
        Template::Abl,
        Template::Porous,
        Template::HeatedPlate,
        Template::Pulse,
        Template::Venturi,
        Template::Gas,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Template::Abl => "Wind over flat ground (ABL inlet)",
            Template::Porous => "Porous zone or screen",
            Template::HeatedPlate => "Heated plate with a solid region (CHT)",
            Template::Pulse => "Pressure pulse through an outlet",
            Template::Venturi => "Cavitating venturi",
            Template::Gas => "Gas properties of hot air",
        }
    }

    /// The marker's text and the command-line equivalent.
    pub fn key(&self) -> &'static str {
        match self {
            Template::Abl => "abl-case",
            Template::Porous => "porous-case",
            Template::HeatedPlate => "heated-plate",
            Template::Pulse => "pulse-case",
            Template::Venturi => "venturi-case",
            Template::Gas => "gas-properties",
        }
    }

    /// The OpenFOAM commands to run in the folder after the write.
    pub fn run_steps(&self) -> &'static str {
        match self {
            Template::Abl | Template::Porous => "blockMesh, then simpleFoam",
            Template::HeatedPlate => {
                "blockMesh, splitMeshRegions -cellZones -overwrite, then chtMultiRegionSimpleFoam"
            }
            Template::Pulse => "blockMesh, then rhoCentralFoam",
            Template::Venturi => "blockMesh, then interPhaseChangeFoam",
            Template::Gas => {
                "nothing: copy constant/thermophysicalProperties into your compressible case"
            }
        }
    }

    /// Whether a solved case can be read back against the prediction.
    pub fn has_result(&self) -> bool {
        !matches!(self, Template::Abl | Template::Gas)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PulseOutlet {
    NonReflecting,
    FixedPressure,
    Supersonic,
}

impl PulseOutlet {
    pub fn label(&self) -> &'static str {
        match self {
            PulseOutlet::NonReflecting => "Non-reflecting (waveTransmissive)",
            PulseOutlet::FixedPressure => "Fixed pressure",
            PulseOutlet::Supersonic => "Supersonic (zero gradient)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GasChoice {
    Polynomial,
    SutherlandFitted,
    Sutherland,
    Constant,
}

impl GasChoice {
    pub fn label(&self) -> &'static str {
        match self {
            GasChoice::Polynomial => "Air, polynomial fit (200-2000 K)",
            GasChoice::SutherlandFitted => "Air, Sutherland fitted to 1000 K",
            GasChoice::Sutherland => "Air, Sutherland (OpenFOAM constants)",
            GasChoice::Constant => "Air, constant properties",
        }
    }

    pub fn model(&self) -> GasModel {
        match self {
            GasChoice::Polynomial => GasModel::air_polynomial(),
            GasChoice::SutherlandFitted => GasModel::air_sutherland_fitted(),
            GasChoice::Sutherland => GasModel::air_sutherland(),
            GasChoice::Constant => GasModel::air_constant(),
        }
    }
}

/// The form's fields (text, as typed).
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateForm {
    pub template: Template,
    // ABL (ADV-17)
    pub abl_u_ref: String,
    pub abl_z_ref: String,
    pub abl_z0: String,
    // Porous (ADV-30)
    pub porous_screen: bool,
    pub porous_darcy: String,
    pub porous_forchheimer: String,
    pub porous_screen_k: String,
    pub porous_length: String,
    pub porous_velocity: String,
    // Heated plate (ADV-29)
    pub plate_thickness: String,
    pub plate_conductivity: String,
    pub plate_air_gap: String,
    pub plate_heat_flux: String,
    pub plate_cold_temperature: String,
    // Pulse (ADV-09)
    pub pulse_outlet: PulseOutlet,
    pub pulse_relaxation: String,
    pub pulse_amplitude: String,
    // Venturi (ADV-40)
    pub venturi_inlet_d: String,
    pub venturi_throat_d: String,
    pub venturi_velocity: String,
    pub venturi_outlet_p: String,
    // Gas (ADV-03)
    pub gas: GasChoice,
    pub gas_internal_energy: bool,
    pub gas_temperatures: String,
    /// The template folder: written into, and read back from.
    pub target: String,
    /// Set by Choose template folder…; the app asks for the folder.
    pub choose_request: bool,
    pub note: Option<Result<String, Vec<String>>>,
    pub result_note: Option<Result<String, String>>,
}

impl Default for TemplateForm {
    fn default() -> Self {
        Self {
            template: Template::Abl,
            abl_u_ref: "10".into(),
            abl_z_ref: "20".into(),
            abl_z0: "0.1".into(),
            porous_screen: false,
            porous_darcy: "1e6".into(),
            porous_forchheimer: "100".into(),
            porous_screen_k: "2".into(),
            porous_length: "0.2".into(),
            porous_velocity: "1".into(),
            plate_thickness: "0.01".into(),
            plate_conductivity: "1".into(),
            plate_air_gap: "0.002".into(),
            plate_heat_flux: "1000".into(),
            plate_cold_temperature: "300".into(),
            pulse_outlet: PulseOutlet::NonReflecting,
            pulse_relaxation: "1".into(),
            pulse_amplitude: "100".into(),
            venturi_inlet_d: "0.05".into(),
            venturi_throat_d: "0.025".into(),
            venturi_velocity: "4.5".into(),
            venturi_outlet_p: "100000".into(),
            gas: GasChoice::Polynomial,
            gas_internal_energy: false,
            gas_temperatures: "300, 1000".into(),
            target: String::new(),
            choose_request: false,
            note: None,
            result_note: None,
        }
    }
}

fn number(name: &str, text: &str) -> Result<f64, String> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{name} is not a number. Enter {name} as a number."))
}

/// Collects number-parse errors so every bad field is named at once.
struct Reader(Vec<String>);

impl Reader {
    fn get(&mut self, name: &str, text: &str) -> f64 {
        number(name, text).unwrap_or_else(|e| {
            self.0.push(e);
            f64::NAN
        })
    }
    fn done<T>(self, value: T) -> Result<T, Vec<String>> {
        if self.0.is_empty() {
            Ok(value)
        } else {
            Err(self.0)
        }
    }
}

/// A spec's own checks on top of the parse.
fn checked<T>(
    spec: Result<T, Vec<String>>,
    problems: impl Fn(&T) -> Vec<String>,
) -> Result<T, Vec<String>> {
    let spec = spec?;
    let p = problems(&spec);
    if p.is_empty() {
        Ok(spec)
    } else {
        Err(p)
    }
}

impl TemplateForm {
    pub fn abl(&self) -> Result<case_writer::abl::AblCaseSpec, Vec<String>> {
        let mut r = Reader(Vec::new());
        let abl = case_writer::abl::AblSpec {
            u_ref_m_s: r.get("The reference speed", &self.abl_u_ref),
            z_ref_m: r.get("The reference height", &self.abl_z_ref),
            z0_m: r.get("The roughness length", &self.abl_z0),
            ..Default::default()
        };
        checked(
            r.done(case_writer::abl::AblCaseSpec {
                abl,
                ..Default::default()
            }),
            |s| s.abl.problems(),
        )
    }

    pub fn porous(&self) -> Result<case_writer::porous::PorousChannelSpec, Vec<String>> {
        use case_writer::porous::{PorousChannelSpec, PorousZone};
        let mut r = Reader(Vec::new());
        let length = r.get("The zone length", &self.porous_length);
        let velocity = r.get("The velocity", &self.porous_velocity);
        let zone = if self.porous_screen {
            PorousZone::screen(
                "porousZone",
                r.get("The loss coefficient", &self.porous_screen_k),
                length,
            )
        } else {
            PorousZone::isotropic(
                "porousZone",
                r.get("The Darcy coefficient", &self.porous_darcy),
                r.get("The Forchheimer coefficient", &self.porous_forchheimer),
            )
        };
        // The same layout `orion porous-case` uses: the zone is centred in the 1 m channel.
        checked(
            r.done(PorousChannelSpec {
                zone_start_m: 0.5 - 0.5 * length,
                zone_length_m: length,
                velocity_m_s: velocity,
                zone,
                ..Default::default()
            }),
            |s| s.problems(),
        )
    }

    pub fn plate(&self) -> Result<case_writer::heated_plate::HeatedPlateSpec, Vec<String>> {
        let mut r = Reader(Vec::new());
        let spec = case_writer::heated_plate::HeatedPlateSpec {
            solid_thickness_m: r.get("The plate thickness", &self.plate_thickness),
            solid_conductivity: r.get("The plate conductivity", &self.plate_conductivity),
            fluid_thickness_m: r.get("The air gap", &self.plate_air_gap),
            heat_flux_w_m2: r.get("The heat flux", &self.plate_heat_flux),
            cold_temperature_k: r.get("The cold temperature", &self.plate_cold_temperature),
            ..Default::default()
        };
        checked(r.done(spec), |s| s.problems())
    }

    pub fn pulse(&self) -> Result<case_writer::acoustic_pulse::PulseSpec, Vec<String>> {
        let mut r = Reader(Vec::new());
        let base = case_writer::acoustic_pulse::PulseSpec::default();
        let amplitude = r.get("The pulse amplitude", &self.pulse_amplitude);
        let outlet = match self.pulse_outlet {
            PulseOutlet::NonReflecting => OutletKind::NonReflecting {
                far_field_pressure_pa: base.pressure_pa,
                far_field_velocity_m_s: [0.0; 3],
                far_field_temperature_k: base.temperature_k,
                relaxation_length_m: r.get("The relaxation length", &self.pulse_relaxation),
                gamma: base.gamma,
            },
            PulseOutlet::FixedPressure => OutletKind::FixedPressure {
                pressure_pa: base.pressure_pa,
            },
            PulseOutlet::Supersonic => OutletKind::Supersonic,
        };
        checked(
            r.done(case_writer::acoustic_pulse::PulseSpec {
                amplitude_pa: amplitude,
                outlet,
                ..base
            }),
            |s| s.problems(),
        )
    }

    pub fn venturi(&self) -> Result<case_writer::venturi::VenturiSpec, Vec<String>> {
        let mut r = Reader(Vec::new());
        let spec = case_writer::venturi::VenturiSpec {
            inlet_diameter_m: r.get("The inlet diameter", &self.venturi_inlet_d),
            throat_diameter_m: r.get("The throat diameter", &self.venturi_throat_d),
            inlet_velocity_m_s: r.get("The inlet velocity", &self.venturi_velocity),
            outlet_pressure_pa: r.get("The outlet pressure", &self.venturi_outlet_p),
            ..Default::default()
        };
        checked(r.done(spec), |s| s.problems())
    }

    pub fn energy(&self) -> Energy {
        if self.gas_internal_energy {
            Energy::SensibleInternalEnergy
        } else {
            Energy::SensibleEnthalpy
        }
    }

    /// The temperatures of the gas table, K.
    pub fn temperatures(&self) -> Result<Vec<f64>, Vec<String>> {
        let mut out = Vec::new();
        for part in self
            .gas_temperatures
            .split([',', ' ', ';'])
            .filter(|s| !s.trim().is_empty())
        {
            match number("Each temperature", part) {
                Ok(t) if t > 0.0 => out.push(t),
                Ok(_) => {
                    return Err(vec![
                        "Each temperature must be above 0 K. Enter temperatures in kelvin.".into(),
                    ])
                }
                Err(_) => {
                    return Err(vec![format!(
                    "'{}' is not a temperature. Enter temperatures in kelvin, separated by commas.",
                    part.trim()
                )])
                }
            }
        }
        if out.is_empty() {
            return Err(vec![
                "Enter at least one temperature in kelvin, for example 300, 1000.".into(),
            ]);
        }
        Ok(out)
    }

    fn gas_file(&self) -> Result<String, Vec<String>> {
        self.temperatures()?;
        self.gas
            .model()
            .thermophysical_properties(self.energy())
            .map_err(|e| vec![e])
    }

    /// Everything the template refuses about the current fields, in words naming the fix.
    pub fn problems(&self) -> Vec<String> {
        fn errs<T>(r: Result<T, Vec<String>>) -> Vec<String> {
            r.err().unwrap_or_default()
        }
        match self.template {
            Template::Abl => errs(self.abl()),
            Template::Porous => errs(self.porous()),
            Template::HeatedPlate => errs(self.plate()),
            Template::Pulse => errs(self.pulse()),
            Template::Venturi => errs(self.venturi()),
            Template::Gas => errs(self.gas_file()),
        }
    }

    /// What theory predicts for the current fields, shown before anything is written. `None`
    /// while a field has a problem.
    pub fn prediction(&self) -> Option<Vec<String>> {
        let lines = match self.template {
            Template::Abl => {
                let a = self.abl().ok()?.abl;
                let mut l = vec![format!(
                    "Friction velocity {:.4} m/s, turbulent kinetic energy {:.4} m2/s2",
                    a.u_star(),
                    a.k()
                )];
                l.push(
                    [2.0, 10.0, 50.0, 100.0, 250.0]
                        .iter()
                        .map(|z| format!("U({z} m) {:.2} m/s", a.velocity(*z)))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                l
            }
            Template::Porous => {
                let s = self.porous().ok()?;
                vec![format!(
                    "Darcy-Forchheimer pressure drop across the zone {:.4} Pa",
                    s.expected_drop_pa()
                )]
            }
            Template::HeatedPlate => {
                let s = self.plate().ok()?;
                vec![format!(
                    "1D conduction: plate surface {:.3} K, heated face {:.3} K",
                    s.surface_temperature_k(),
                    s.heated_face_temperature_k()
                )]
            }
            Template::Pulse => {
                let s = self.pulse().ok()?;
                vec![format!(
                    "Speed of sound {:.1} m/s; the pulse reaches the probe at {:.3e} s, a \
                     reflection would at {:.3e} s; the run ends at {:.3e} s",
                    s.speed_of_sound(),
                    s.incident_arrival_s(),
                    s.reflection_arrival_s(),
                    s.end_time_s()
                )]
            }
            Template::Venturi => {
                let s = self.venturi().ok()?;
                vec![format!(
                    "Throat velocity {:.3} m/s, Bernoulli throat pressure {:.0} Pa, cavitation \
                     number {:.3}: {}; {} cells",
                    s.throat_velocity_m_s(),
                    s.ideal_throat_pressure_pa(),
                    s.cavitation_number(),
                    if s.expects_vapour() {
                        "vapour expected"
                    } else {
                        "no vapour expected"
                    },
                    s.cell_count()
                )]
            }
            Template::Gas => {
                self.gas_file().ok()?;
                let gas = self.gas.model();
                let (lo, hi) = case_writer::gas_properties::AIR_FIT_RANGE_K;
                self.temperatures()
                    .ok()?
                    .into_iter()
                    .map(|t| {
                        let (mu, kappa) = (gas.viscosity(t), gas.conductivity(t));
                        let mut line = format!(
                            "{t} K: viscosity {mu:.4e} Pa s, conductivity {kappa:.4e} W/m K, cp {:.1} J/kg K",
                            gas.cp(t)
                        );
                        if let Some((rm, rk)) = air_reference(t) {
                            line.push_str(&format!(
                                " (published air: viscosity {:+.2} percent, conductivity {:+.2} percent)",
                                percent_difference(mu, rm),
                                percent_difference(kappa, rk)
                            ));
                        }
                        if !(lo..=hi).contains(&t) {
                            line.push_str(&format!(
                                " Warning: outside {lo}-{hi} K, the value is extrapolated."
                            ));
                        }
                        line
                    })
                    .collect()
            }
        };
        Some(lines)
    }

    /// The target folder, or the problem with it: new, empty or already this template (its
    /// marker names it), never the project's own case and never a folder with other files.
    pub fn target_dir(&self, own_case: &Path) -> Result<PathBuf, String> {
        let text = self.target.trim();
        if text.is_empty() {
            return Err(NO_TARGET_TEXT.to_string());
        }
        let dir = PathBuf::from(text);
        let same = match (dir.canonicalize(), own_case.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => dir == own_case,
        };
        if same {
            return Err(SAME_CASE_TEXT.to_string());
        }
        if dir.is_dir() {
            let empty = std::fs::read_dir(&dir)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
            let ours = std::fs::read_to_string(dir.join(MARKER_FILE))
                .map(|t| t.trim() == self.template.key())
                .unwrap_or(false);
            if !empty && !ours {
                return Err(NOT_EMPTY_TEXT.to_string());
            }
        }
        Ok(dir)
    }

    fn write_into(&self, dir: &Path) -> Result<(), Vec<String>> {
        match self.template {
            Template::Abl => case_writer::abl::write_abl_case(dir, &self.abl()?),
            Template::Porous => case_writer::porous::write_porous_channel(dir, &self.porous()?),
            Template::HeatedPlate => {
                case_writer::heated_plate::write_heated_plate(dir, &self.plate()?)
            }
            Template::Pulse => case_writer::acoustic_pulse::write_pulse_case(dir, &self.pulse()?),
            Template::Venturi => {
                case_writer::venturi::write_venturi_case(dir, &self.venturi()?).map(|_| ())
            }
            Template::Gas => {
                let text = self.gas_file()?;
                std::fs::create_dir_all(dir.join("constant"))
                    .and_then(|_| {
                        std::fs::write(dir.join("constant/thermophysicalProperties"), text)
                    })
                    .map_err(|e| {
                        vec![format!(
                            "Could not write constant/thermophysicalProperties ({e}). Choose a \
                             folder you can write to."
                        )]
                    })
            }
        }
    }

    /// Writes the template; the note says what was written and what to run, or what to fix.
    /// True when written.
    pub fn write(&mut self, own_case: &Path) -> bool {
        let problems = self.problems();
        let result = if !problems.is_empty() {
            Err(problems)
        } else {
            self.target_dir(own_case)
                .map_err(|e| vec![e])
                .and_then(|dir| {
                    self.write_into(&dir)?;
                    std::fs::write(dir.join(MARKER_FILE), self.template.key()).map_err(|e| {
                        vec![format!(
                            "Could not write {MARKER_FILE} ({e}). Choose a folder you can write to."
                        )]
                    })
                })
        };
        match result {
            Ok(()) => {
                let read = if self.template.has_result() {
                    " When it has run, press Read result."
                } else {
                    ""
                };
                self.note = Some(Ok(format!(
                    "Wrote the {} template (the same files as orion {}). Run {} in the folder.{read}",
                    self.template.label().to_lowercase(),
                    self.template.key(),
                    self.template.run_steps()
                )));
                true
            }
            Err(p) => {
                self.note = Some(Err(p));
                false
            }
        }
    }

    /// Reads the solved template case in `target` against the prediction, with the reader the
    /// command's `--report` uses. Returns whether a result was read.
    pub fn read_result(&mut self) -> bool {
        let text = self.target.trim();
        let result = if text.is_empty() {
            Err(NO_READ_TARGET_TEXT.to_string())
        } else {
            let dir = PathBuf::from(text);
            let first = |p: Vec<String>| p.into_iter().next().unwrap_or_default();
            match self.template {
                Template::Porous => self.porous().map_err(first).and_then(|s| {
                    let m = case_writer::porous::measured_drop_pa(&dir, &s)?;
                    let e = s.expected_drop_pa();
                    Ok(format!(
                        "Measured pressure drop {m:.4} Pa, Darcy-Forchheimer {e:.4} Pa ({:+.3} percent)",
                        (m - e) / e * 100.0
                    ))
                }),
                Template::HeatedPlate => self.plate().map_err(first).and_then(|s| {
                    let (sa, ba, tc) = (
                        s.surface_temperature_k(),
                        s.heated_face_temperature_k(),
                        s.cold_temperature_k,
                    );
                    let (m, b) = case_writer::heated_plate::plate_temperatures(
                        &dir,
                        &s.iterations.to_string(),
                    )?;
                    Ok(format!(
                        "Plate surface {m:.3} K (theory {sa:.3} K, {:+.3} percent of the rise); \
                         heated face {b:.3} K (theory {ba:.3} K, {:+.3} percent of the rise)",
                        (m - sa) / (sa - tc) * 100.0,
                        (b - ba) / (ba - tc) * 100.0
                    ))
                }),
                Template::Pulse => self.pulse().map_err(first).and_then(|s| {
                    let r = case_writer::acoustic_pulse::reflection_report(&dir, &s)?;
                    Ok(format!(
                        "Outlet {}: outgoing pulse {:.3} Pa, reflected {:.4} Pa, reflection {:.3} \
                         percent (a non-reflecting outlet should stay below 5 percent)",
                        s.outlet.label(),
                        r.incident_pa,
                        r.reflected_pa,
                        r.reflection_percent
                    ))
                }),
                Template::Venturi => self.venturi().map_err(first).and_then(|s| {
                    let r = case_writer::venturi::cavitation_report(&dir, &s)?;
                    Ok(format!(
                        "Time {} s: {} of {} cells carry vapour, lowest pressure {:.0} Pa; {} cells \
                         are below the vapour pressure without vapour",
                        r.time_s, r.vapour_cells, r.cells, r.min_pressure_pa,
                        r.below_psat_without_vapour
                    ))
                }),
                Template::Abl | Template::Gas => Err(
                    "This template has no solved result to read. Its prediction above is the result."
                        .to_string(),
                ),
            }
        };
        let ok = result.is_ok();
        self.result_note = Some(result);
        ok
    }

    fn template_fields(&mut self, ui: &mut Ui) {
        match self.template {
            Template::Abl => {
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Reference speed (m/s)", &mut self.abl_u_ref, "10", 50.0);
                    field(ui, "at height (m)", &mut self.abl_z_ref, "20", 50.0);
                    field(ui, "Roughness length z0 (m)", &mut self.abl_z0, "0.1", 50.0);
                    crate::option_help::button(ui, "study.template_abl_roughness");
                });
            }
            Template::Porous => {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        &mut self.porous_screen,
                        "Thin screen (loss coefficient only)",
                    );
                    if self.porous_screen {
                        field(
                            ui,
                            "Loss coefficient K",
                            &mut self.porous_screen_k,
                            "2",
                            50.0,
                        );
                    } else {
                        field(ui, "Darcy d (1/m2)", &mut self.porous_darcy, "1e6", 60.0);
                        field(
                            ui,
                            "Forchheimer f (1/m)",
                            &mut self.porous_forchheimer,
                            "100",
                            50.0,
                        );
                    }
                    crate::option_help::button(ui, "study.template_porous_coefficients");
                });
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Zone length (m)", &mut self.porous_length, "0.2", 50.0);
                    field(ui, "Velocity (m/s)", &mut self.porous_velocity, "1", 50.0);
                });
            }
            Template::HeatedPlate => {
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        "Plate thickness (m)",
                        &mut self.plate_thickness,
                        "0.01",
                        50.0,
                    );
                    field(
                        ui,
                        "Plate conductivity (W/m K)",
                        &mut self.plate_conductivity,
                        "1",
                        50.0,
                    );
                    field(ui, "Air gap (m)", &mut self.plate_air_gap, "0.002", 50.0);
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        "Heat flux (W/m2)",
                        &mut self.plate_heat_flux,
                        "1000",
                        60.0,
                    );
                    field(
                        ui,
                        "Cold temperature (K)",
                        &mut self.plate_cold_temperature,
                        "300",
                        50.0,
                    );
                    crate::option_help::button(ui, "study.template_plate");
                });
            }
            Template::Pulse => {
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Outlet");
                    egui::ComboBox::from_id_source("template_pulse_outlet")
                        .selected_text(self.pulse_outlet.label())
                        .show_ui(ui, |ui| {
                            for o in [
                                PulseOutlet::NonReflecting,
                                PulseOutlet::FixedPressure,
                                PulseOutlet::Supersonic,
                            ] {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.pulse_outlet,
                                    o,
                                    o.label(),
                                )
                                .on_hover_text(crate::option_hints::pulse_outlet(o));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(crate::widgets::choose_hover("Outlet"));
                    crate::option_help::button(ui, "study.template_pulse_outlet");
                    if self.pulse_outlet == PulseOutlet::NonReflecting {
                        field(
                            ui,
                            "Relaxation length (m)",
                            &mut self.pulse_relaxation,
                            "1",
                            50.0,
                        );
                    }
                    field(ui, "Amplitude (Pa)", &mut self.pulse_amplitude, "100", 50.0);
                });
            }
            Template::Venturi => {
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        "Inlet diameter (m)",
                        &mut self.venturi_inlet_d,
                        "0.05",
                        50.0,
                    );
                    field(
                        ui,
                        "Throat diameter (m)",
                        &mut self.venturi_throat_d,
                        "0.025",
                        50.0,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        "Inlet velocity (m/s)",
                        &mut self.venturi_velocity,
                        "4.5",
                        50.0,
                    );
                    field(
                        ui,
                        "Outlet pressure (Pa)",
                        &mut self.venturi_outlet_p,
                        "100000",
                        70.0,
                    );
                    crate::option_help::button(ui, "study.template_venturi");
                });
            }
            Template::Gas => {
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Gas model");
                    egui::ComboBox::from_id_source("template_gas_model")
                        .selected_text(self.gas.label())
                        .show_ui(ui, |ui| {
                            for g in [
                                GasChoice::Polynomial,
                                GasChoice::SutherlandFitted,
                                GasChoice::Sutherland,
                                GasChoice::Constant,
                            ] {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.gas,
                                    g,
                                    g.label(),
                                )
                                .on_hover_text(crate::option_hints::gas(g));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(crate::widgets::choose_hover("Gas model"));
                    crate::option_help::button(ui, "study.template_gas_model");
                    ui.checkbox(
                        &mut self.gas_internal_energy,
                        "Internal energy (rhoCentralFoam) instead of enthalpy",
                    )
                    .on_hover_text("Solve for internal energy rather than enthalpy");
                });
                ui.horizontal_wrapped(|ui| {
                    field(
                        ui,
                        "Temperatures (K)",
                        &mut self.gas_temperatures,
                        "300, 1000",
                        160.0,
                    );
                });
            }
        }
    }

    /// Draws the section; true when Write template case wrote the case.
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
        crate::widgets::group::GroupExt::show_remembered(
            header,
            ui,
            "advanced_templates/section",
            |ui| {
                ui.label(INTRO_TEXT);
                ui.horizontal_wrapped(|ui| {
                    let l = ui.label("Template");
                    let before = self.template;
                    egui::ComboBox::from_id_source("template_choice")
                        .selected_text(self.template.label())
                        .show_ui(ui, |ui| {
                            for t in Template::ALL {
                                crate::widgets::selectable::selectable_value(
                                    ui,
                                    &mut self.template,
                                    t,
                                    t.label(),
                                )
                                .on_hover_text(crate::option_hints::template(t));
                            }
                        })
                        .response
                        .labelled_by(l.id)
                        .on_hover_text(crate::widgets::choose_hover("Template"));
                    if self.template != before {
                        self.note = None;
                        self.result_note = None;
                    }
                });
                self.template_fields(ui);
                ui.add_space(4.0);
                ui.strong("What theory predicts");
                match self.prediction() {
                    Some(lines) => {
                        for l in lines {
                            ui.label(l);
                        }
                    }
                    None => {
                        for p in self.problems() {
                            ui.colored_label(error, p);
                        }
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    field(ui, "Template folder", &mut self.target, "", 320.0);
                    if ui
                        .button(CHOOSE_LABEL)
                        .on_hover_text("Choose the folder for the template case")
                        .clicked()
                    {
                        self.choose_request = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(WRITE_LABEL)
                        .on_hover_text("Write the template's OpenFOAM files into the folder")
                        .clicked()
                    {
                        written = self.write(own_case);
                    }
                    if self.template.has_result()
                        && ui
                            .button(READ_LABEL)
                            .on_hover_text("Read the solved case in the folder against theory")
                            .clicked()
                    {
                        self.read_result();
                    }
                });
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
                match &self.result_note {
                    Some(Ok(s)) => {
                        ui.label(s.as_str());
                    }
                    Some(Err(p)) => {
                        ui.colored_label(error, p.as_str());
                    }
                    None => {}
                }
            },
        );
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

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "orion-adv-template-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn form(template: Template, target: &Path) -> TemplateForm {
        TemplateForm {
            template,
            target: target.to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    fn same_files(a: &Path, b: &Path, files: &[&str]) {
        for f in files {
            assert_eq!(
                std::fs::read_to_string(a.join(f)).unwrap(),
                std::fs::read_to_string(b.join(f)).unwrap(),
                "{f}"
            );
        }
    }

    /// ADV-17: the GUI writes the same ABL case `orion abl-case` writes, and shows the friction
    /// velocity and log-law profile before the write.
    #[test]
    fn test_adv_17_gui_writes_the_abl_case() {
        let (t, own, r) = (scratch("abl"), scratch("abl-own"), scratch("abl-ref"));
        let mut f = form(Template::Abl, &t);
        let lines = f.prediction().unwrap();
        assert!(lines[0].starts_with("Friction velocity"), "{lines:?}");
        assert!(f.write(&own), "{:?}", f.note);
        case_writer::abl::write_abl_case(&r, &case_writer::abl::AblCaseSpec::default()).unwrap();
        same_files(&t, &r, &["0/U", "0/k", "0/epsilon", "system/blockMeshDict"]);
        assert!(!f.template.has_result());
        // A zero roughness is refused with the fix named and nothing written.
        let t2 = scratch("abl-bad");
        let mut bad = form(Template::Abl, &t2);
        bad.abl_z0 = "0".into();
        assert!(!bad.write(&own));
        assert!(!t2.exists());
        for d in [t, own, r] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-30: the porous zone and the screen write the case of `orion porous-case`, the
    /// prediction is the Darcy-Forchheimer drop, and Read result on an unsolved case says so.
    #[test]
    fn test_adv_30_gui_writes_the_porous_case() {
        let (t, own, r) = (scratch("por"), scratch("por-own"), scratch("por-ref"));
        let mut f = form(Template::Porous, &t);
        assert!(f.prediction().unwrap()[0].contains("Darcy-Forchheimer"));
        assert!(f.write(&own), "{:?}", f.note);
        case_writer::porous::write_porous_channel(&r, &f.porous().unwrap()).unwrap();
        same_files(&t, &r, &["system/fvOptions", "system/blockMeshDict"]);
        assert!(!f.read_result());
        assert!(matches!(f.result_note, Some(Err(_))));
        f.porous_screen = true;
        assert!(f.write(&own), "{:?}", f.note);
        let expected = f.porous().unwrap().expected_drop_pa();
        // A screen with K = 2 at 1 m/s in air: K rho U^2 / 2 = 1.2 Pa.
        assert!((expected - 1.2).abs() < 1e-9, "{expected}");
        for d in [t, own, r] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-29: the heated plate writes the CHT case and predicts the 1D conduction temperatures.
    #[test]
    fn test_adv_29_gui_writes_the_heated_plate() {
        let (t, own, r) = (scratch("cht"), scratch("cht-own"), scratch("cht-ref"));
        let mut f = form(Template::HeatedPlate, &t);
        let s = f.plate().unwrap();
        assert_eq!(s, case_writer::heated_plate::HeatedPlateSpec::default());
        assert!(f.prediction().unwrap()[0].contains("plate surface"));
        assert!(f.write(&own), "{:?}", f.note);
        case_writer::heated_plate::write_heated_plate(&r, &s).unwrap();
        same_files(&t, &r, &["system/blockMeshDict", "system/controlDict"]);
        let Some(Ok(note)) = &f.note else { panic!() };
        assert!(note.contains("splitMeshRegions"), "{note}");
        f.plate_conductivity = "0".into();
        assert!(!f.problems().is_empty());
        for d in [t, own, r] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-09: each outlet writes the pulse case of `orion pulse-case`.
    #[test]
    fn test_adv_09_gui_writes_the_pulse_case() {
        let own = scratch("pulse-own");
        for (i, o) in [
            PulseOutlet::NonReflecting,
            PulseOutlet::FixedPressure,
            PulseOutlet::Supersonic,
        ]
        .into_iter()
        .enumerate()
        {
            let t = scratch(&format!("pulse{i}"));
            let r = scratch(&format!("pulse-ref{i}"));
            let mut f = form(Template::Pulse, &t);
            f.pulse_outlet = o;
            assert!(f.prediction().unwrap()[0].starts_with("Speed of sound"));
            assert!(f.write(&own), "{:?}", f.note);
            case_writer::acoustic_pulse::write_pulse_case(&r, &f.pulse().unwrap()).unwrap();
            same_files(&t, &r, &["0/p", "0/U", "0/T", "system/controlDict"]);
            for d in [t, r] {
                let _ = std::fs::remove_dir_all(d);
            }
        }
        let _ = std::fs::remove_dir_all(own);
    }

    /// ADV-40: the venturi writes the case of `orion venturi-case` and predicts vapour at the
    /// default 4.5 m/s.
    #[test]
    fn test_adv_40_gui_writes_the_venturi() {
        let (t, own, r) = (scratch("ven"), scratch("ven-own"), scratch("ven-ref"));
        let mut f = form(Template::Venturi, &t);
        assert!(f.prediction().unwrap()[0].contains("vapour expected"));
        assert!(f.write(&own), "{:?}", f.note);
        case_writer::venturi::write_venturi_case(&r, &f.venturi().unwrap()).unwrap();
        same_files(
            &t,
            &r,
            &["system/blockMeshDict", "constant/transportProperties"],
        );
        for d in [t, own, r] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// ADV-03: the gas table shows viscosity and conductivity at 300 and 1000 K against the
    /// published air values, and the write is the file `orion gas-properties --write` writes.
    #[test]
    fn test_adv_03_gui_gas_table_and_file() {
        let (t, own) = (scratch("gas"), scratch("gas-own"));
        let mut f = form(Template::Gas, &t);
        let lines = f.prediction().unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("300 K"), "{lines:?}");
        assert!(lines[1].contains("published air"), "{lines:?}");
        assert!(f.write(&own), "{:?}", f.note);
        assert_eq!(
            std::fs::read_to_string(t.join("constant/thermophysicalProperties")).unwrap(),
            GasModel::air_polynomial()
                .thermophysical_properties(Energy::SensibleEnthalpy)
                .unwrap()
        );
        f.gas_temperatures = "hot".into();
        assert!(f.problems()[0].contains("'hot' is not a temperature"));
        // The polynomial model refuses internal energy; the problem is shown, nothing written.
        f.gas_temperatures = "300".into();
        f.gas_internal_energy = true;
        assert!(!f.problems().is_empty());
        for d in [t, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The folder is checked: none, the project's own case, another template's folder and a
    /// folder with other files are refused; the same template's folder is written again.
    #[test]
    fn test_adv_template_folder_is_checked() {
        let own = scratch("chk-own");
        std::fs::create_dir_all(&own).unwrap();
        let mut f = TemplateForm::default();
        assert_eq!(f.target_dir(&own).unwrap_err(), NO_TARGET_TEXT);
        f.target = own.to_string_lossy().into_owned();
        assert_eq!(f.target_dir(&own).unwrap_err(), SAME_CASE_TEXT);
        let t = scratch("chk");
        f.target = t.to_string_lossy().into_owned();
        assert!(f.write(&own));
        assert!(f.write(&own), "the same template is written again");
        f.template = Template::Porous;
        assert_eq!(f.target_dir(&own).unwrap_err(), NOT_EMPTY_TEXT);
        f.read_result();
        assert!(matches!(f.result_note, Some(Err(_))));
        f.target.clear();
        assert!(!f.read_result());
        assert_eq!(f.result_note, Some(Err(NO_READ_TARGET_TEXT.to_string())));
        for d in [t, own] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The section draws every template without panicking, and its options are in options.csv.
    #[test]
    fn test_adv_templates_section_renders_and_its_options_are_listed() {
        let ctx = egui::Context::default();
        let own = PathBuf::from("none");
        for t in Template::ALL {
            let mut f = TemplateForm {
                template: t,
                note: Some(Err(vec!["A problem. Fix it.".into()])),
                result_note: Some(Ok("Result".into())),
                ..Default::default()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    f.render(ui, &own, &Default::default());
                });
            });
        }
        let rows = crate::option_panel::of_panel(crate::screens::study_parameters::PANEL);
        assert!(rows.iter().filter(|r| r.section == HEADING).count() >= 6);
    }
}
