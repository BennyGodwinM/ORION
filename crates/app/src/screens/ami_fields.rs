//! MSH-28 / MSH-29: the Mesh Workspace's rotating AMI zones as typed: one block of fields per
//! zone (the same fields as the MRF zone, without the non-rotating patches, and the interface
//! refinement level), and their parse into `meshing::ami::AmiZone`s.

use super::rotor_fields::{RotorFields, FIELD_LABELS};
use meshing::ami::{AmiZone, DEFAULT_INTERFACE_LEVEL};

pub const AMI_HEADING: ui_text::Text = ui_text::text!("ami_fields.ami_heading");
pub const AMI_ADD_LABEL: ui_text::Text = ui_text::text!("ami_fields.ami_add_label");
pub const LEVEL_LABEL: ui_text::Text = ui_text::text!("ami_fields.level_label");

/// The most zones the editor offers.
pub const MAX_ZONES: usize = 8;

/// One zone's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct AmiRow {
    pub fields: RotorFields,
    pub level: String,
}

impl AmiRow {
    /// A new zone named `rotor<n>`.
    pub fn new(n: usize) -> Self {
        let mut fields = RotorFields::default();
        fields.text[0] = format!("rotor{n}");
        AmiRow {
            fields,
            level: DEFAULT_INTERFACE_LEVEL.to_string(),
        }
    }

    pub fn from_zone(zone: &AmiZone) -> Self {
        AmiRow {
            fields: RotorFields::from_zone(&zone.zone),
            level: zone.interface_level.to_string(),
        }
    }
}

/// Where a problem is shown: the zone (0-based) and the field (an index of `FIELD_LABELS`, or
/// `FIELD_LABELS.len()` for the level), or `None` for a problem of the set of zones.
#[derive(Clone, Debug, PartialEq)]
pub struct AmiProblem {
    pub place: Option<(usize, usize)>,
    pub message: String,
}

/// The editor's zones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AmiFields {
    pub rows: Vec<AmiRow>,
}

impl AmiFields {
    pub fn from_zones(zones: &[AmiZone]) -> Self {
        AmiFields {
            rows: zones.iter().map(AmiRow::from_zone).collect(),
        }
    }

    /// The zones the fields describe, or the first problem and where it is.
    pub fn parse(&self) -> Result<Vec<AmiZone>, AmiProblem> {
        let mut zones = Vec::new();
        for (r, row) in self.rows.iter().enumerate() {
            let zone = row.fields.parse().map_err(|(field, message)| AmiProblem {
                place: Some((r, field)),
                message,
            })?;
            let level = row.level.trim().parse::<u32>().map_err(|_| AmiProblem {
                place: Some((r, FIELD_LABELS.len())),
                message: ui_text::tr!(
                    "ami_fields.enter_the_interface_level_as_a",
                    ami = meshing::ami::MAX_INTERFACE_LEVEL
                ),
            })?;
            let zone = AmiZone {
                zone,
                interface_level: level,
            };
            zone.validate().map_err(|message| AmiProblem {
                place: Some((r, FIELD_LABELS.len())),
                message,
            })?;
            zones.push(zone);
        }
        meshing::ami::validate_all(&zones).map_err(|message| AmiProblem {
            place: None,
            message,
        })?;
        Ok(zones)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(name: &str, x: &str) -> AmiRow {
        let mut row = AmiRow::new(1);
        row.fields.text[0] = name.into();
        row.fields.text[1] = x.into();
        row.fields.text[7] = "0.4".into();
        row.fields.text[8] = "1".into();
        row.fields.text[9] = "150".into();
        row
    }

    #[test]
    fn test_msh_28_fields_parse_to_zones_and_back() {
        let fields = AmiFields {
            rows: vec![filled("left", "-0.6"), filled("right", "0.6")],
        };
        let zones = fields.parse().unwrap();
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[1].zone.origin[0], 0.6);
        assert_eq!(zones[0].interface_level, 2);
        assert_eq!(AmiFields::from_zones(&zones), fields);
        assert_eq!(AmiFields::default().parse().unwrap(), vec![]);
    }

    #[test]
    fn test_msh_28_a_bad_field_is_named_with_its_zone_and_place() {
        let mut bad = filled("right", "0.6");
        bad.fields.text[7] = "wide".into();
        let fields = AmiFields {
            rows: vec![filled("left", "-0.6"), bad],
        };
        let p = fields.parse().unwrap_err();
        assert_eq!(p.place, Some((1, 7)));
        assert!(p.message.contains("zone radius"), "{}", p.message);

        let mut level = filled("left", "-0.6");
        level.level = "0".into();
        let p = AmiFields { rows: vec![level] }.parse().unwrap_err();
        assert_eq!(p.place, Some((0, FIELD_LABELS.len())));
        assert!(p.message.contains("from 1 to"), "{}", p.message);

        // Two zones on top of each other are a problem of the set, not of one field.
        let p = AmiFields {
            rows: vec![filled("a", "0"), filled("b", "0.1")],
        }
        .parse()
        .unwrap_err();
        assert_eq!(p.place, None);
        assert!(p.message.contains("overlap"), "{}", p.message);
    }
}
