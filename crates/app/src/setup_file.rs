//! INT-06: a case setup (Case Setup's every input, `WizardState`) exported to and imported
//! from an open text format: TOML, one setting per line, so two setups compare with any text
//! tool and a setup that differs in one value differs in one line.
//!
//! The file starts with `orion_case_setup = 1` (its format version), then the `[setup]` table.
//! Values are kept as typed (text fields stay text), so an import gives back exactly what was
//! exported.

use case_writer::wizard_state::WizardState;

/// The format version this build writes and reads.
pub const FORMAT_VERSION: u32 = 1;

/// The comment at the top of every exported file.
pub const HEADER: ui_text::Text = ui_text::text!("setup_file.header");

#[derive(serde::Serialize, serde::Deserialize)]
struct SetupFile {
    orion_case_setup: u32,
    setup: WizardState,
}

/// The setup as text.
pub fn to_text(setup: &WizardState) -> Result<String, String> {
    let body = toml::to_string(&SetupFile {
        orion_case_setup: FORMAT_VERSION,
        setup: setup.clone(),
    })
    .map_err(|e| ui_text::tr!("setup_file.the_setup_could_not_be_written", e = e))?;
    Ok(format!("{HEADER}{body}"))
}

/// Reads a setup. The error says what is wrong (the caller names the file and the action).
pub fn from_text(text: &str) -> Result<WizardState, String> {
    let value: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        ui_text::tr!("setup_file.it_is_not_valid_toml", message = e.message())
    })?;
    match value
        .get("orion_case_setup")
        .and_then(toml::Value::as_integer)
    {
        Some(v) if v == i64::from(FORMAT_VERSION) => {}
        Some(v) => {
            return Err(ui_text::tr!(
                "setup_file.it_is_case_setup_format_and",
                v = v,
                FORMAT_VERSION = FORMAT_VERSION
            ))
        }
        None => return Err(ui_text::tr!("setup_file.it_is_not_an_orion_case").into()),
    }
    let file: SetupFile = toml::from_str(text).map_err(|e| {
        ui_text::tr!(
            "setup_file.a_setting_cannot_be_read",
            message = e.message().trim()
        )
    })?;
    Ok(file.setup)
}

/// What an import changes in `current`: the imported setup, with patch roles and conditions
/// taken only for the patches the current mesh has (the others keep theirs). Returns the merged
/// setup and the imported patch names the mesh does not have.
pub fn merge_into_current(
    current: &WizardState,
    imported: WizardState,
) -> (WizardState, Vec<String>) {
    let mut merged = imported;
    let imported_patches = std::mem::take(&mut merged.patch_roles);
    let mut rows = current.patch_roles.clone();
    for row in &mut rows {
        if let Some(from) = imported_patches
            .iter()
            .find(|p| p.patch_name == row.patch_name)
        {
            row.role = from.role;
            row.velocity_condition = from.velocity_condition;
            row.pressure_condition = from.pressure_condition;
        }
    }
    let missing = imported_patches
        .iter()
        .filter(|p| !rows.iter().any(|r| r.patch_name == p.patch_name))
        .map(|p| p.patch_name.clone())
        .collect();
    merged.patch_roles = rows;
    (merged, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use case_writer::wizard_state::{PatchAssignment, PatchRole};

    fn setup() -> WizardState {
        let mut s = WizardState::default();
        s.prefill_declared_defaults(Some(0.3));
        s.inlet_velocity_text = "30".into();
        s.turbulence_intensity_text = "1".into();
        s.patch_roles = vec![
            PatchAssignment {
                patch_name: "inlet".into(),
                mesh_patch_type: Some("patch".into()),
                role: Some(PatchRole::Inlet),
                velocity_condition: None,
                pressure_condition: None,
            },
            PatchAssignment {
                patch_name: "wing".into(),
                mesh_patch_type: Some("wall".into()),
                role: Some(PatchRole::Wall),
                velocity_condition: None,
                pressure_condition: None,
            },
        ];
        s.raw_overrides.insert(
            "system/fvSchemes".into(),
            "FoamFile\n{\n}\nddtSchemes { default steadyState; }\n".into(),
        );
        s
    }

    #[test]
    fn round_trips_exactly() {
        let s = setup();
        let text = to_text(&s).unwrap();
        assert!(text.starts_with(HEADER.get()));
        assert!(text.contains("orion_case_setup = 1\n"), "{text}");
        assert_eq!(from_text(&text).unwrap(), s);
    }

    /// INT-06 pass criterion: two case setups that differ in one value give a text difference
    /// of one line.
    #[test]
    fn test_int_06_setups_differing_in_one_value_differ_in_one_line() {
        let a = setup();
        let mut b = a.clone();
        b.controls.angle_of_attack_text = "4".into();
        let (ta, tb) = (to_text(&a).unwrap(), to_text(&b).unwrap());
        let (la, lb): (Vec<&str>, Vec<&str>) = (ta.lines().collect(), tb.lines().collect());
        assert_eq!(la.len(), lb.len());
        let changed: Vec<(&str, &str)> = la
            .iter()
            .zip(&lb)
            .filter(|(x, y)| x != y)
            .map(|(x, y)| (*x, *y))
            .collect();
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(
            changed[0].1.starts_with("angle_of_attack_text = "),
            "{changed:?}"
        );
        // A patch's role too.
        let mut c = a.clone();
        c.patch_roles[1].role = Some(PatchRole::Outlet);
        let tc = to_text(&c).unwrap();
        let diff = ta.lines().zip(tc.lines()).filter(|(x, y)| x != y).count();
        assert_eq!(diff, 1);
    }

    #[test]
    fn refuses_other_files_naming_why() {
        assert!(from_text("not = [toml")
            .unwrap_err()
            .contains("not valid TOML"));
        assert!(from_text("a = 1\n")
            .unwrap_err()
            .contains("not an ORION case setup"));
        let e = from_text("orion_case_setup = 9\n").unwrap_err();
        assert!(e.contains("format 9"), "{e}");
        let e =
            from_text("orion_case_setup = 1\n[setup]\nunit_system = \"Furlongs\"\n").unwrap_err();
        assert!(e.contains("cannot be read"), "{e}");
    }

    #[test]
    fn import_keeps_the_meshs_patches() {
        let current = setup();
        let mut imported = setup();
        imported.inlet_velocity_text = "45".into();
        imported.patch_roles[1].role = Some(PatchRole::Freestream);
        imported.patch_roles.push(PatchAssignment {
            patch_name: "tail".into(),
            mesh_patch_type: Some("wall".into()),
            role: Some(PatchRole::Wall),
            velocity_condition: None,
            pressure_condition: None,
        });
        let (merged, missing) = merge_into_current(&current, imported);
        assert_eq!(missing, ["tail"]);
        assert_eq!(merged.inlet_velocity_text, "45");
        assert_eq!(merged.patch_roles.len(), 2);
        assert_eq!(merged.patch_roles[1].role, Some(PatchRole::Freestream));
    }
}
