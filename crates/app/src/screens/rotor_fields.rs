//! MSH-26 / MSH-27: the Mesh Workspace's rotating-zone fields as typed, and their parse into a
//! `meshing::rotor_zone::RotorZone`.

use meshing::rotor_zone::{Rotation, RotorZone};

pub const ROTOR_HEADING: ui_text::Text = ui_text::text!("rotor_fields.rotor_heading");
pub const ROTOR_SWITCH_LABEL: ui_text::Text = ui_text::text!("rotor_fields.rotor_switch_label");

/// The rate's unit, as the combo offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateUnit {
    Rpm,
    RadPerSecond,
}

impl RateUnit {
    pub fn label(self) -> &'static str {
        match self {
            RateUnit::Rpm => "rpm",
            RateUnit::RadPerSecond => "rad/s",
        }
    }
}

/// The captions, in field order (`RotorFields::parse` reports a problem by index).
pub const FIELD_LABELS: [ui_text::Text; 10] = [
    ui_text::text!("rotor_fields.rotor_zone_name"),
    ui_text::text!("rotor_fields.origin_x"),
    ui_text::text!("rotor_fields.origin_y"),
    ui_text::text!("rotor_fields.origin_z"),
    ui_text::text!("rotor_fields.axis_x"),
    ui_text::text!("rotor_fields.axis_y"),
    ui_text::text!("rotor_fields.axis_z"),
    ui_text::text!("rotor_fields.zone_radius"),
    ui_text::text!("rotor_fields.zone_extent_along_the_axis"),
    ui_text::text!("rotor_fields.rotation_rate"),
];
pub const PATCHES_LABEL: ui_text::Text = ui_text::text!("rotor_fields.patches_label");

#[derive(Clone, Debug, PartialEq)]
pub struct RotorFields {
    /// In `FIELD_LABELS` order.
    pub text: [String; 10],
    pub unit: RateUnit,
    pub patches: String,
}

impl Default for RotorFields {
    fn default() -> Self {
        let mut text: [String; 10] = Default::default();
        text[0] = "rotor".into();
        for (i, v) in [(1, "0"), (2, "0"), (3, "0"), (4, "0"), (5, "0"), (6, "1")] {
            text[i] = v.into();
        }
        RotorFields {
            text,
            unit: RateUnit::Rpm,
            patches: String::new(),
        }
    }
}

impl RotorFields {
    pub fn from_zone(zone: &RotorZone) -> Self {
        let n = |v: f64| format!("{v}");
        let (rate, unit) = match zone.rotation {
            Rotation::Rpm(v) => (v, RateUnit::Rpm),
            Rotation::RadPerSecond(v) => (v, RateUnit::RadPerSecond),
        };
        RotorFields {
            text: [
                zone.name.clone(),
                n(zone.origin[0]),
                n(zone.origin[1]),
                n(zone.origin[2]),
                n(zone.axis[0]),
                n(zone.axis[1]),
                n(zone.axis[2]),
                n(zone.radius),
                n(zone.extent),
                n(rate),
            ],
            unit,
            patches: zone.non_rotating_patches.join(", "),
        }
    }

    /// The zone the fields describe, or the index of the first bad field and what to fix.
    pub fn parse(&self) -> Result<RotorZone, (usize, String)> {
        let num = |i: usize| -> Result<f64, (usize, String)> {
            self.text[i]
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    (
                        i,
                        ui_text::tr!(
                            "rotor_fields.enter_as_a_number_such_as",
                            i = FIELD_LABELS[i].to_lowercase()
                        ),
                    )
                })
        };
        let name = self.text[0].trim().to_string();
        let mut origin = [0.0; 3];
        let mut axis = [0.0; 3];
        for k in 0..3 {
            origin[k] = num(1 + k)?;
            axis[k] = num(4 + k)?;
        }
        let rate = num(9)?;
        let zone = RotorZone {
            name,
            origin,
            axis,
            radius: num(7)?,
            extent: num(8)?,
            rotation: match self.unit {
                RateUnit::Rpm => Rotation::Rpm(rate),
                RateUnit::RadPerSecond => Rotation::RadPerSecond(rate),
            },
            non_rotating_patches: self
                .patches
                .split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
        };
        zone.validate().map_err(|e| {
            let index = if e.contains("name") && !e.contains("patch") {
                0
            } else if e.contains("axis") {
                4
            } else if e.contains("radius") {
                7
            } else if e.contains("extent") {
                8
            } else {
                9
            };
            (index, e)
        })?;
        Ok(zone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> RotorFields {
        let mut f = RotorFields::default();
        f.text[7] = "0.3".into();
        f.text[8] = "0.4".into();
        f.text[9] = "600".into();
        f
    }

    #[test]
    fn test_msh_26_fields_parse_to_a_zone_and_back() {
        let mut f = filled();
        f.patches = "shroud, hub".into();
        let z = f.parse().unwrap();
        assert_eq!(z.radius, 0.3);
        assert_eq!(z.non_rotating_patches, ["shroud", "hub"]);
        assert_eq!(RotorFields::from_zone(&z), f);
    }

    #[test]
    fn test_msh_26_a_bad_field_is_named_with_its_index() {
        let mut f = filled();
        f.text[7] = "wide".into();
        let (i, e) = f.parse().unwrap_err();
        assert_eq!(i, 7);
        assert!(e.contains("zone radius"), "{e}");
        let mut f = filled();
        f.text[4].clear();
        f.text[5].clear();
        f.text[6] = "0".into();
        f.text[4] = "0".into();
        f.text[5] = "0".into();
        assert_eq!(f.parse().unwrap_err().0, 4);
        let mut f = filled();
        f.text[8] = "-1".into();
        assert_eq!(f.parse().unwrap_err().0, 8);
    }

    #[test]
    fn test_msh_27_the_unit_picks_the_rotation() {
        let mut f = filled();
        f.unit = RateUnit::RadPerSecond;
        assert_eq!(f.parse().unwrap().rotation, Rotation::RadPerSecond(600.0));
    }
}
