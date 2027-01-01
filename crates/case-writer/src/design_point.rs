//! ORN-C-002 / ORN-C-004: the design-point file another tool (AVIDES first) writes next to
//! its exported geometry, so ORION takes the geometry's unit and axes, the force reference
//! values and the flight condition from a file instead of having them retyped.
//!
//! Format `orion-design-point/1` (JSON, SI), documented in `docs/contracts/design-point-format.md`:
//!
//! ```json
//! {
//!   "schema": "orion-design-point/1",
//!   "producer": {"tool": "AVIDES", "tool_version": "0.9.0", "project_name": "Light twin"},
//!   "geometry": {"file": "model.stl", "length_unit": "m",
//!                "axes": {"x": "aft", "y": "right", "z": "up"}},
//!   "reference": {"area_m2": 16.2, "chord_m": 1.5, "span_m": 11.0,
//!                 "moment_centre_m": [2.1, 0.0, 0.3]},
//!   "flight_condition": {"altitude_m": 2438.4, "speed_m_s": 66.9, "mach": 0.2,
//!                        "density_kg_m3": 0.9629, "alpha_deg": 2.0, "beta_deg": 0.0}
//! }
//! ```
//!
//! Every block and value except `schema` and `producer.tool` is optional; a value that is
//! missing is left as it is in Case Setup. When `altitude_m` is given, a missing density or
//! speed (from `mach`) and the kinematic viscosity come from the 1976 US Standard Atmosphere,
//! and each is marked as derived. ORION's own frame is x downstream (aft), y right (span), z
//! up; `axes` says which way each of the file's axes points, and the moment centre is in the
//! file's axes.

use crate::atmosphere::standard_atmosphere;
use crate::units::{LengthUnit, Quantity};
use crate::wizard_state::{FieldId, WizardState};

/// The schema name and version this reader accepts.
pub const SCHEMA: &str = "orion-design-point/1";
/// The name of the design-point file kept next to a geometry file `<stem>.<ext>`.
pub fn sidecar_name(geometry_stem: &str) -> String {
    format!("{geometry_stem}.design-point.json")
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct DesignPoint {
    pub schema: String,
    pub producer: Producer,
    #[serde(default)]
    pub geometry: Option<GeometryFrame>,
    #[serde(default)]
    pub reference: Option<Reference>,
    #[serde(default)]
    pub flight_condition: Option<FlightCondition>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Producer {
    pub tool: String,
    #[serde(default)]
    pub tool_version: Option<String>,
    #[serde(default)]
    pub project_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct GeometryFrame {
    #[serde(default)]
    pub file: Option<String>,
    pub length_unit: String,
    pub axes: Axes,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Axes {
    pub x: String,
    pub y: String,
    pub z: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Reference {
    #[serde(default)]
    pub area_m2: Option<f64>,
    #[serde(default)]
    pub chord_m: Option<f64>,
    #[serde(default)]
    pub span_m: Option<f64>,
    #[serde(default)]
    pub moment_centre_m: Option<[f64; 3]>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct FlightCondition {
    #[serde(default)]
    pub altitude_m: Option<f64>,
    #[serde(default)]
    pub speed_m_s: Option<f64>,
    #[serde(default)]
    pub mach: Option<f64>,
    #[serde(default)]
    pub density_kg_m3: Option<f64>,
    #[serde(default)]
    pub alpha_deg: Option<f64>,
    #[serde(default)]
    pub beta_deg: Option<f64>,
}

/// How the geometry file's coordinates map to ORION's frame: `p_orion = rotation * (scale * p)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometryTransform {
    pub length_unit: LengthUnit,
    /// Row-major; column `i` is where the file's axis `i` points in ORION's frame.
    pub rotation: [[f64; 3]; 3],
}

impl GeometryTransform {
    /// `true` when the file's axes already are ORION's.
    pub fn is_identity_rotation(&self) -> bool {
        self.rotation == [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    }

    /// A point in the file's axes and unit, in ORION's axes, metres.
    pub fn to_orion_metres(&self, p: [f64; 3]) -> [f64; 3] {
        let s = self.length_unit.metres_per_unit();
        let r = &self.rotation;
        [0, 1, 2].map(|i| s * (r[i][0] * p[0] + r[i][1] * p[1] + r[i][2] * p[2]))
    }
}

/// One Case Setup value set from the file: what it is, what it was set to, and where it came
/// from (shown to the user and kept as the change-history justification).
#[derive(Clone, Debug, PartialEq)]
pub struct AppliedValue {
    /// The Case Setup field it set.
    pub id: FieldId,
    /// The field's label as shown, with its unit.
    pub field: String,
    pub value: String,
    pub source: String,
}

/// What applying a design point did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub values: Vec<AppliedValue>,
    /// Values read but not used by Case Setup (span, Mach, altitude), as "label: value".
    pub shown_only: Vec<String>,
}

/// Parses and validates a design-point file. Errors name the problem and the fix.
pub fn parse(text: &str) -> Result<DesignPoint, String> {
    let dp: DesignPoint = serde_json::from_str(text)
        .map_err(|e| ui_text::tr!("case_writer.design_point.it_is_not_a_design_point", e = e))?;
    if dp.schema != SCHEMA {
        return Err(ui_text::tr!(
            "case_writer.design_point.its_schema_is_and_this_orion",
            schema = dp.schema,
            SCHEMA = SCHEMA
        ));
    }
    if dp.producer.tool.trim().is_empty() {
        return Err(ui_text::tr!("case_writer.design_point.producer_tool_is_empty_it_must").into());
    }
    if let Some(g) = &dp.geometry {
        geometry_transform(g)?;
    }
    if let Some(r) = &dp.reference {
        positive("reference.area_m2", r.area_m2)?;
        positive("reference.chord_m", r.chord_m)?;
        positive("reference.span_m", r.span_m)?;
        if let Some(c) = r.moment_centre_m {
            if c.iter().any(|v| !v.is_finite()) {
                return Err(ui_text::tr!(
                    "case_writer.design_point.reference_moment_centre_m_must_be"
                )
                .into());
            }
        }
    }
    if let Some(f) = &dp.flight_condition {
        positive("flight_condition.speed_m_s", f.speed_m_s)?;
        positive("flight_condition.density_kg_m3", f.density_kg_m3)?;
        positive("flight_condition.mach", f.mach)?;
        for (name, v) in [
            ("flight_condition.alpha_deg", f.alpha_deg),
            ("flight_condition.beta_deg", f.beta_deg),
        ] {
            if let Some(v) = v {
                if !v.is_finite() || v.abs() > 90.0 {
                    return Err(ui_text::tr!(
                        "case_writer.design_point.is_it_must_be_between_90",
                        name = name,
                        v = v
                    ));
                }
            }
        }
        if let Some(h) = f.altitude_m {
            standard_atmosphere(h).map_err(|e| {
                ui_text::tr!(
                    "case_writer.design_point.flight_condition_altitude_m",
                    e = e
                )
            })?;
        }
    }
    Ok(dp)
}

fn positive(name: &str, v: Option<f64>) -> Result<(), String> {
    match v {
        Some(v) if !(v.is_finite() && v > 0.0) => Err(ui_text::tr!(
            "case_writer.design_point.is_it_must_be_a_number",
            name = name,
            v = v
        )),
        _ => Ok(()),
    }
}

/// The length unit named by `text` (`m`, `mm`, `cm`, `in`, `ft`).
pub fn length_unit(text: &str) -> Result<LengthUnit, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "m" | "metre" | "meter" | "metres" | "meters" => Ok(LengthUnit::Metre),
        "mm" | "millimetre" | "millimeter" => Ok(LengthUnit::Millimetre),
        "cm" | "centimetre" | "centimeter" => Ok(LengthUnit::Centimetre),
        "in" | "inch" | "inches" => Ok(LengthUnit::Inch),
        "ft" | "foot" | "feet" => Ok(LengthUnit::Foot),
        other => Err(ui_text::tr!(
            "case_writer.design_point.geometry_length_unit_is_not_one",
            other = other
        )),
    }
}

/// A direction word as a unit vector in ORION's frame (x aft, y right, z up).
fn direction(axis: &str, word: &str) -> Result<[f64; 3], String> {
    Ok(match word.trim().to_ascii_lowercase().as_str() {
        "aft" | "downstream" | "back" => [1.0, 0.0, 0.0],
        "forward" | "upstream" | "front" => [-1.0, 0.0, 0.0],
        "right" | "starboard" => [0.0, 1.0, 0.0],
        "left" | "port" => [0.0, -1.0, 0.0],
        "up" => [0.0, 0.0, 1.0],
        "down" => [0.0, 0.0, -1.0],
        other => {
            return Err(ui_text::tr!(
                "case_writer.design_point.geometry_axes_is_not_one_of",
                axis = axis,
                other = other
            ))
        }
    })
}

/// The geometry's unit and the rotation from its axes to ORION's. The axes must be three
/// different directions forming a right-handed set (a mirrored set would turn the body inside
/// out).
pub fn geometry_transform(g: &GeometryFrame) -> Result<GeometryTransform, String> {
    let unit = length_unit(&g.length_unit)?;
    let cols = [
        direction("x", &g.axes.x)?,
        direction("y", &g.axes.y)?,
        direction("z", &g.axes.z)?,
    ];
    let [a, b, c] = cols;
    let cross = crate::wizard_state::cross(a, b);
    let det: f64 = (0..3).map(|i| cross[i] * c[i]).sum();
    if det.abs() < 0.5 {
        return Err(
            ui_text::tr!("case_writer.design_point.geometry_axes_name_the_same_direction").into(),
        );
    }
    if det < 0.0 {
        return Err(
            ui_text::tr!("case_writer.design_point.geometry_axes_form_a_left_handed").into(),
        );
    }
    let mut rotation = [[0.0; 3]; 3];
    for (j, col) in cols.iter().enumerate() {
        for i in 0..3 {
            rotation[i][j] = col[i];
        }
    }
    Ok(GeometryTransform {
        length_unit: unit,
        rotation,
    })
}

/// `value` to at most ten significant digits, without trailing zeros.
fn num(value: f64) -> String {
    let rounded: f64 = format!("{value:.9e}").parse().unwrap_or(value);
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    rounded.to_string()
}

/// Fills the Case Setup fields the design point has values for. `unit` is the project's
/// length unit (reference lengths and the moment centre are typed in it); velocity, density
/// and viscosity are written in the wizard's unit system. Force monitoring is switched on when
/// any reference value is set. `file_name` names the file in each source.
pub fn apply(
    dp: &DesignPoint,
    wizard: &mut WizardState,
    unit: Option<LengthUnit>,
    file_name: &str,
) -> Result<Applied, String> {
    let mut out = Applied::default();
    let tool = dp.producer.tool.trim();
    let from = |key: &str| {
        ui_text::tr!(
            "case_writer.design_point.design_point",
            tool = tool,
            file_name = file_name,
            key = key
        )
    };
    let reference = dp.reference.clone().unwrap_or_default();
    let flight = dp.flight_condition.clone().unwrap_or_default();
    let needs_unit = reference.area_m2.is_some()
        || reference.chord_m.is_some()
        || reference.moment_centre_m.is_some();
    let length = match (needs_unit, unit) {
        (true, None) => {
            return Err(
                ui_text::tr!("case_writer.design_point.the_project_has_no_length_unit").into(),
            )
        }
        (_, u) => u,
    };
    let system = wizard.unit_system;
    let label = |q: Quantity| system.unit(q);

    if let (Some(a), Some(u)) = (reference.area_m2, length) {
        let m = u.metres_per_unit();
        wizard.reference_area_text = num(a / (m * m));
        out.values.push(AppliedValue {
            id: FieldId::ReferenceArea,
            field: ui_text::tr!(
                "case_writer.design_point.reference_area_2",
                label = u.label()
            ),
            value: wizard.reference_area_text.clone(),
            source: from("reference.area_m2"),
        });
    }
    if let (Some(c), Some(u)) = (reference.chord_m, length) {
        wizard.reference_length_text = num(u.from_metres(c));
        out.values.push(AppliedValue {
            id: FieldId::ReferenceLength,
            field: ui_text::tr!(
                "case_writer.design_point.reference_length",
                label = u.label()
            ),
            value: wizard.reference_length_text.clone(),
            source: from("reference.chord_m"),
        });
    }
    if let (Some(c), Some(u)) = (reference.moment_centre_m, length) {
        // The moment centre is in the geometry's axes (metres); turn it into ORION's.
        let c = match &dp.geometry {
            Some(g) => {
                let t = geometry_transform(g)?;
                let r = &t.rotation;
                [0, 1, 2].map(|i| r[i][0] * c[0] + r[i][1] * c[1] + r[i][2] * c[2])
            }
            None => c,
        };
        let ids = [
            FieldId::MomentCentreX,
            FieldId::MomentCentreY,
            FieldId::MomentCentreZ,
        ];
        for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
            wizard.moment_centre_text[i] = num(u.from_metres(c[i]));
            out.values.push(AppliedValue {
                id: ids[i],
                field: ui_text::tr!(
                    "case_writer.design_point.moment_centre",
                    axis = axis,
                    label = u.label()
                ),
                value: wizard.moment_centre_text[i].clone(),
                source: from(&format!("reference.moment_centre_m[{i}]")),
            });
        }
    }
    if let Some(b) = reference.span_m {
        out.shown_only
            .push(ui_text::tr!("case_writer.design_point.span_m", b = num(b)));
    }

    let atmosphere = flight
        .altitude_m
        .map(standard_atmosphere)
        .transpose()
        .map_err(|e| {
            ui_text::tr!(
                "case_writer.design_point.flight_condition_altitude_m",
                e = e
            )
        })?;
    if let Some(h) = flight.altitude_m {
        out.shown_only.push(ui_text::tr!(
            "case_writer.design_point.altitude_m",
            h = num(h)
        ));
    }
    let density = match (flight.density_kg_m3, atmosphere) {
        (Some(d), _) => Some((d, from("flight_condition.density_kg_m3"))),
        (None, Some(s)) => Some((
            s.density_kg_m3,
            ui_text::tr!(
                "case_writer.design_point.n_1976_us_standard_atmosphere_at_the",
                from = from("flight_condition.altitude_m")
            ),
        )),
        (None, None) => None,
    };
    if let Some((d, source)) = density {
        wizard.freestream_density_text = num(system.from_si(Quantity::Density, d));
        out.values.push(AppliedValue {
            id: FieldId::FreestreamDensity,
            field: ui_text::tr!(
                "case_writer.design_point.freestream_density",
                label = label(Quantity::Density)
            ),
            value: wizard.freestream_density_text.clone(),
            source,
        });
    }
    let speed = match (flight.speed_m_s, flight.mach, atmosphere) {
        (Some(v), _, _) => Some((v, from("flight_condition.speed_m_s"))),
        (None, Some(m), Some(s)) => Some((
            m * s.speed_of_sound_mps,
            ui_text::tr!(
                "case_writer.design_point.times_the_speed_of_sound_at",
                from = from("flight_condition.mach"),
                from2 = from("flight_condition.altitude_m")
            ),
        )),
        _ => None,
    };
    if let Some((v, source)) = speed {
        wizard.inlet_velocity_text = num(system.from_si(Quantity::Velocity, v));
        out.values.push(AppliedValue {
            id: FieldId::InletVelocity,
            field: ui_text::tr!(
                "case_writer.design_point.inlet_velocity",
                label = label(Quantity::Velocity)
            ),
            value: wizard.inlet_velocity_text.clone(),
            source,
        });
    }
    if let Some(s) = atmosphere {
        wizard.kinematic_viscosity_text =
            num(system.from_si(Quantity::KinematicViscosity, s.kinematic_viscosity_m2_s));
        out.values.push(AppliedValue {
            id: FieldId::KinematicViscosity,
            field: ui_text::tr!(
                "case_writer.design_point.kinematic_viscosity",
                label = label(Quantity::KinematicViscosity)
            ),
            value: wizard.kinematic_viscosity_text.clone(),
            source: ui_text::tr!(
                "case_writer.design_point.n_1976_us_standard_atmosphere_sutherland",
                from = from("flight_condition.altitude_m")
            ),
        });
    }
    if let Some(m) = flight.mach {
        out.shown_only
            .push(ui_text::tr!("case_writer.design_point.mach", m = num(m)));
    }
    if let Some(a) = flight.alpha_deg {
        wizard.controls.angle_of_attack_text = num(a);
        out.values.push(AppliedValue {
            id: FieldId::AngleOfAttack,
            field: ui_text::tr!("case_writer.design_point.angle_of_attack_deg").into(),
            value: wizard.controls.angle_of_attack_text.clone(),
            source: from("flight_condition.alpha_deg"),
        });
    }
    if let Some(b) = flight.beta_deg {
        wizard.controls.sideslip_text = num(b);
        out.values.push(AppliedValue {
            id: FieldId::Sideslip,
            field: ui_text::tr!("case_writer.design_point.sideslip_deg").into(),
            value: wizard.controls.sideslip_text.clone(),
            source: from("flight_condition.beta_deg"),
        });
    }
    if needs_unit {
        wizard.force_monitoring = true;
    }
    if out.values.is_empty() && out.shown_only.is_empty() {
        return Err(ui_text::tr!("case_writer.design_point.it_has_no_reference_values_and").into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"{
      "schema": "orion-design-point/1",
      "producer": {"tool": "AVIDES", "tool_version": "0.9.0", "project_name": "Light twin"},
      "geometry": {"file": "model.stl", "length_unit": "m",
                   "axes": {"x": "aft", "y": "right", "z": "up"}},
      "reference": {"area_m2": 16.2, "chord_m": 1.5, "span_m": 11.0,
                    "moment_centre_m": [2.1, 0.0, 0.3]},
      "flight_condition": {"altitude_m": 2438.4, "mach": 0.2, "alpha_deg": 2.0, "beta_deg": 0.0}
    }"#;

    #[test]
    fn full_file_fills_references_and_inflow_with_sources() {
        let dp = parse(FULL).unwrap();
        let mut w = WizardState::default();
        let applied = apply(
            &dp,
            &mut w,
            Some(LengthUnit::Metre),
            "model.design-point.json",
        )
        .unwrap();
        assert_eq!(w.reference_area_text, "16.2");
        assert_eq!(w.reference_length_text, "1.5");
        assert_eq!(
            w.moment_centre_text,
            ["2.1".to_string(), "0".into(), "0.3".into()]
        );
        assert!(w.force_monitoring);
        assert_eq!(w.controls.angle_of_attack_text, "2");
        // Density and speed come from the standard atmosphere at 8000 ft.
        let s = standard_atmosphere(2438.4).unwrap();
        let rho: f64 = w.freestream_density_text.parse().unwrap();
        assert!((rho - s.density_kg_m3).abs() < 1e-6, "{rho}");
        assert!((rho - 0.9629).abs() < 1e-3, "{rho}");
        let v: f64 = w.inlet_velocity_text.parse().unwrap();
        assert!((v - 0.2 * s.speed_of_sound_mps).abs() < 1e-6);
        let nu: f64 = w.kinematic_viscosity_text.parse().unwrap();
        assert!((nu - s.kinematic_viscosity_m2_s).abs() / nu < 1e-8);
        let area = applied
            .values
            .iter()
            .find(|v| v.field.starts_with("Reference area"))
            .unwrap();
        assert_eq!(
            area.source,
            "AVIDES design point model.design-point.json: reference.area_m2"
        );
        let speed = applied
            .values
            .iter()
            .find(|v| v.field.starts_with("Inlet velocity"))
            .unwrap();
        assert!(
            speed.source.contains("flight_condition.mach"),
            "{}",
            speed.source
        );
        assert!(applied.shown_only.iter().any(|i| i == "Span: 11 m"));
        assert!(applied.shown_only.iter().any(|i| i == "Mach: 0.2"));
    }

    #[test]
    fn values_convert_to_project_length_unit_and_imperial_system() {
        let dp = parse(FULL).unwrap();
        let mut w = WizardState {
            unit_system: crate::units::UnitSystem::Imperial,
            ..Default::default()
        };
        apply(&dp, &mut w, Some(LengthUnit::Foot), "f.json").unwrap();
        let area: f64 = w.reference_area_text.parse().unwrap();
        assert!((area - 16.2 / (0.3048 * 0.3048)).abs() < 1e-6);
        let x: f64 = w.moment_centre_text[0].parse().unwrap();
        assert!((x - 2.1 / 0.3048).abs() < 1e-8);
        let v: f64 = w.inlet_velocity_text.parse().unwrap();
        let s = standard_atmosphere(2438.4).unwrap();
        assert!((v * 0.3048 - 0.2 * s.speed_of_sound_mps).abs() < 1e-6);
    }

    #[test]
    fn explicit_speed_and_density_win_over_the_atmosphere() {
        let text = FULL.replace(
            r#""mach": 0.2"#,
            r#""mach": 0.2, "speed_m_s": 60.0, "density_kg_m3": 1.0"#,
        );
        let mut w = WizardState::default();
        let a = apply(&parse(&text).unwrap(), &mut w, Some(LengthUnit::Metre), "f").unwrap();
        assert_eq!(w.inlet_velocity_text, "60");
        assert_eq!(w.freestream_density_text, "1");
        let d = a
            .values
            .iter()
            .find(|v| v.field.starts_with("Freestream density"))
            .unwrap();
        assert!(d.source.ends_with("flight_condition.density_kg_m3"));
    }

    #[test]
    fn openvsp_axes_are_orion_axes_and_others_rotate() {
        let g = |x: &str, y: &str, z: &str, u: &str| GeometryFrame {
            file: None,
            length_unit: u.into(),
            axes: Axes {
                x: x.into(),
                y: y.into(),
                z: z.into(),
            },
        };
        let t = geometry_transform(&g("aft", "right", "up", "m")).unwrap();
        assert!(t.is_identity_rotation());
        // Body axes (x forward, y right, z down) are right-handed: x and z flip.
        let t = geometry_transform(&g("forward", "right", "down", "mm")).unwrap();
        assert_eq!(t.length_unit, LengthUnit::Millimetre);
        assert_eq!(
            t.to_orion_metres([1000.0, 2000.0, 3000.0]),
            [-1.0, 2.0, -3.0]
        );
        // Mirrored or repeated axes are refused.
        assert!(geometry_transform(&g("aft", "left", "up", "m"))
            .unwrap_err()
            .contains("left-handed"));
        assert!(geometry_transform(&g("aft", "aft", "up", "m"))
            .unwrap_err()
            .contains("same direction"));
        assert!(geometry_transform(&g("aft", "right", "up", "yd"))
            .unwrap_err()
            .contains("not one of"));
    }

    #[test]
    fn moment_centre_turns_into_orion_axes() {
        let text = FULL
            .replace(r#""x": "aft""#, r#""x": "forward""#)
            .replace(r#""z": "up""#, r#""z": "down""#);
        let mut w = WizardState::default();
        apply(&parse(&text).unwrap(), &mut w, Some(LengthUnit::Metre), "f").unwrap();
        assert_eq!(
            w.moment_centre_text,
            ["-2.1".to_string(), "0".into(), "-0.3".into()]
        );
    }

    #[test]
    fn bad_files_name_the_problem() {
        assert!(parse("{}").unwrap_err().contains("not a design-point file"));
        let wrong = FULL.replace("orion-design-point/1", "orion-design-point/9");
        assert!(parse(&wrong).unwrap_err().contains("orion-design-point/1"));
        let neg = FULL.replace("16.2", "-1");
        assert!(parse(&neg).unwrap_err().contains("reference.area_m2"));
        let alpha = FULL.replace(r#""alpha_deg": 2.0"#, r#""alpha_deg": 120"#);
        assert!(parse(&alpha).unwrap_err().contains("alpha_deg"));
        let high = FULL.replace("2438.4", "200000");
        assert!(parse(&high).unwrap_err().contains("altitude_m"));
    }

    #[test]
    fn references_need_a_project_unit() {
        let mut w = WizardState::default();
        let e = apply(&parse(FULL).unwrap(), &mut w, None, "f").unwrap_err();
        assert!(e.contains("import the geometry first"));
        // A flight condition alone needs no unit.
        let only = r#"{"schema":"orion-design-point/1","producer":{"tool":"AVIDES"},
            "flight_condition":{"speed_m_s":50,"alpha_deg":4}}"#;
        let a = apply(&parse(only).unwrap(), &mut w, None, "f").unwrap();
        assert_eq!(a.values.len(), 2);
        assert!(!w.force_monitoring);
    }
}
