//! INT-17: in-situ extraction. The solver writes only the data the user chooses — cutting
//! planes of chosen fields every few steps — and the full fields only when asked (every `M`
//! steps) or at the end of the run, so a large case does not fill the disk with a full set of
//! fields at every write time.
//!
//! The plan is written into `system/controlDict`: a `surfaces` function object named
//! `inSituSlices` (`cuttingPlane` surfaces with a `pointAndNormalDict`, VTK, written for OpenFOAM v2406; OpenFOAM 11 is not checked) that
//! carries `OWNER_MARKER` and, as comment lines, the write settings it replaced; `restore`
//! puts those back and removes the entry. An entry of that name the user wrote is never touched.

use crate::functions_block::{
    functions_entry_body, functions_entry_names, insert_or_append_functions_entry,
    is_valid_openfoam_word, remove_functions_entry,
};

/// The function object's name and its `postProcessing/<name>` output folder.
pub const ENTRY: &str = "inSituSlices";

/// The marker line the entry carries.
pub const OWNER_MARKER: &str = "// ORION: INT-17 in-situ slices (written by in-situ-case)";

const SAVED: &str = "// ORION: INT-17 saved ";

/// One cutting plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub name: String,
    /// A point on the plane, metres.
    pub point: [f64; 3],
    /// The plane's normal (any length above 0).
    pub normal: [f64; 3],
}

/// What to extract and how often to write what.
#[derive(Clone, Debug, PartialEq)]
pub struct InSituPlan {
    pub slices: Vec<Slice>,
    /// The fields sampled on every slice (`p`, `U`).
    pub fields: Vec<String>,
    /// Write the slices every this many time steps.
    pub every_steps: u32,
    /// Write the full fields every this many steps; `None` writes them once, at the end.
    pub full_field_every: Option<u32>,
}

/// `Ok` when the plan can be written, else the problem and the fix.
pub fn check(plan: &InSituPlan) -> Result<(), String> {
    if plan.slices.is_empty() {
        return Err("No slice is chosen. Add at least one slice with a point and a normal.".into());
    }
    if plan.fields.is_empty() {
        return Err(
            "No field is chosen. Name at least one field to sample (for example p, U).".into(),
        );
    }
    if plan.every_steps == 0 {
        return Err("The slice interval must be at least 1 step. Raise it.".into());
    }
    if plan.full_field_every == Some(0) {
        return Err("The full-field interval must be at least 1 step. Raise it, or leave it out to write the full fields once, at the end.".into());
    }
    for f in &plan.fields {
        if !is_valid_openfoam_word(f) {
            return Err(format!(
                "'{f}' is not a field name. Use letters, digits and underscores, like p or U."
            ));
        }
    }
    for (i, s) in plan.slices.iter().enumerate() {
        if !is_valid_openfoam_word(&s.name) {
            return Err(format!(
                "'{}' is not a slice name. Use letters, digits and underscores.",
                s.name
            ));
        }
        if plan.slices[..i].iter().any(|o| o.name == s.name) {
            return Err(format!(
                "The slice {} is listed twice. Give each slice its own name.",
                s.name
            ));
        }
        if s.point.iter().chain(&s.normal).any(|v| !v.is_finite()) {
            return Err(format!(
                "The slice {} has a value that is not a number. Correct it.",
                s.name
            ));
        }
        if s.normal.iter().all(|v| *v == 0.0) {
            return Err(format!(
                "The slice {} has a normal of 0 0 0. Give a direction, for example 0 0 1.",
                s.name
            ));
        }
    }
    Ok(())
}

fn vec3(v: [f64; 3]) -> String {
    format!("({} {} {})", v[0], v[1], v[2])
}

fn top(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let rest = l.strip_prefix(key)?;
        rest.starts_with([' ', '\t'])
            .then(|| rest.trim().trim_end_matches(';').trim().to_string())
    })
}

fn entry_text(plan: &InSituPlan, saved: &[(String, Option<String>)]) -> String {
    let mut s = format!("    {ENTRY}\n    {{\n        {OWNER_MARKER}\n");
    for (key, value) in saved {
        s.push_str(&format!(
            "        {SAVED}{key} {}\n",
            value.as_deref().unwrap_or("-")
        ));
    }
    s.push_str("        type            surfaces;\n");
    s.push_str("        libs            (\"libsampling.so\");\n");
    s.push_str("        writeControl    timeStep;\n");
    s.push_str(&format!("        writeInterval   {};\n", plan.every_steps));
    s.push_str("        surfaceFormat   vtk;\n");
    s.push_str("        interpolationScheme cellPoint;\n");
    s.push_str(&format!(
        "        fields          ({});\n",
        plan.fields.join(" ")
    ));
    s.push_str("        surfaces\n        (\n");
    for sl in &plan.slices {
        s.push_str(&format!(
            "            {}\n            {{\n                type            cuttingPlane;\n                planeType       pointAndNormal;\n                pointAndNormalDict\n                {{\n                    point       {};\n                    normal      {};\n                }}\n                interpolate     true;\n            }}\n",
            sl.name,
            vec3(sl.point),
            vec3(sl.normal)
        ));
    }
    s.push_str("        );\n    }\n");
    s
}

/// Whether `entry` in `text` is the one this module wrote.
fn is_ours(text: &str, name: &str) -> bool {
    functions_entry_body(text, name).is_some_and(|b| b.contains(OWNER_MARKER))
}

fn number(text: &str, key: &str) -> Option<f64> {
    top(text, key)?.parse().ok()
}

/// `controlDict` text with the plan written: the slice entry added (replacing an earlier one of
/// ours) and the full-field writing changed to what the plan says. A user's own `inSituSlices`
/// entry is refused.
pub fn apply(control_dict: &str, plan: &InSituPlan) -> Result<String, String> {
    check(plan)?;
    let mut text = control_dict.to_string();
    // The settings to put back: those saved by an earlier apply, else the ones in the file now.
    let saved: Vec<(String, Option<String>)> = if is_ours(&text, ENTRY) {
        saved_settings(&text)
    } else {
        if functions_entry_names(&text).iter().any(|n| n == ENTRY) {
            return Err(format!(
                "controlDict already has an entry named {ENTRY} that ORION did not write. Rename or remove it, then try again."
            ));
        }
        ["writeControl", "writeInterval", "purgeWrite"]
            .iter()
            .map(|k| (k.to_string(), top(&text, k)))
            .collect()
    };
    if is_ours(&text, ENTRY) {
        text = remove_functions_entry(&text, ENTRY);
    }
    // Full fields: every M steps, or once at the end of the run.
    let adjustable =
        top(&text, "adjustTimeStep").is_some_and(|v| v == "yes" || v == "on" || v == "true");
    let start = number(&text, "startTime").unwrap_or(0.0);
    let end = number(&text, "endTime");
    let delta = number(&text, "deltaT");
    let (control, interval) = match (plan.full_field_every, end, delta) {
        (Some(m), _, _) => ("timeStep".to_string(), m.to_string()),
        (None, Some(end), Some(_)) if adjustable => {
            ("adjustableRunTime".to_string(), format!("{}", end - start))
        }
        (None, Some(end), Some(dt)) if dt > 0.0 => (
            "timeStep".to_string(),
            format!("{}", ((end - start) / dt).round().max(1.0)),
        ),
        _ => {
            return Err(
                "controlDict has no endTime and deltaT, so the end of the run cannot be found. Set them in Case Setup, or give --full-every."
                    .into(),
            )
        }
    };
    text = crate::dict_writer::set_top_level_entry(text, "writeControl", &control);
    text = crate::dict_writer::set_top_level_entry(text, "writeInterval", &interval);
    text = crate::dict_writer::set_top_level_entry(text, "purgeWrite", "0");
    Ok(insert_or_append_functions_entry(
        text,
        &entry_text(plan, &saved),
    ))
}

fn saved_settings(text: &str) -> Vec<(String, Option<String>)> {
    let Some(body) = functions_entry_body(text, ENTRY) else {
        return Vec::new();
    };
    body.lines()
        .filter_map(|l| l.trim().strip_prefix(SAVED))
        .filter_map(|rest| {
            let (k, v) = rest.split_once(' ')?;
            Some((k.to_string(), (v != "-").then(|| v.to_string())))
        })
        .collect()
}

/// `controlDict` text with the entry removed and the write settings it replaced put back.
/// `None` when the entry is not there (or is the user's own).
pub fn restore(control_dict: &str) -> Option<String> {
    if !is_ours(control_dict, ENTRY) {
        return None;
    }
    let saved = saved_settings(control_dict);
    let mut text = remove_functions_entry(control_dict, ENTRY);
    for (key, value) in saved {
        if let Some(v) = value {
            text = crate::dict_writer::set_top_level_entry(text, &key, &v);
        }
    }
    Some(text)
}

/// Whether the plan is in `control_dict`.
pub fn is_applied(control_dict: &str) -> bool {
    is_ours(control_dict, ENTRY)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL: &str = "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    object controlDict;\n}\napplication     icoFoam;\nstartFrom       startTime;\nstartTime       0;\nstopAt          endTime;\nendTime         0.1;\ndeltaT          0.0002;\nwriteControl    timeStep;\nwriteInterval   100;\npurgeWrite      0;\nwriteFormat     ascii;\n";

    fn plan() -> InSituPlan {
        InSituPlan {
            slices: vec![Slice {
                name: "mid".into(),
                point: [0.05, 0.05, 0.005],
                normal: [0.0, 0.0, 1.0],
            }],
            fields: vec!["p".into(), "U".into()],
            every_steps: 50,
            full_field_every: None,
        }
    }

    #[test]
    fn test_int_17_apply_writes_the_slices_and_one_full_write_at_the_end() {
        let out = apply(CONTROL, &plan()).unwrap();
        assert!(out.contains("inSituSlices"));
        assert!(out.contains("type            cuttingPlane;"));
        assert!(out.contains("point       (0.05 0.05 0.005);"));
        assert!(out.contains("fields          (p U);"));
        // 0.1 / 0.0002 = 500 steps: the full fields are written once, at the end.
        assert!(out.contains("writeInterval   500;"), "{out}");
        assert!(is_applied(&out));
        // Applying again replaces, never duplicates, and keeps the first run's saved settings.
        let mut p2 = plan();
        p2.every_steps = 20;
        let again = apply(&out, &p2).unwrap();
        assert_eq!(again.matches("inSituSlices").count(), 1);
        assert!(again.contains("writeInterval   20;"));
        let back = restore(&again).unwrap();
        assert_eq!(back.matches("inSituSlices").count(), 0);
        assert!(back.contains("writeInterval   100;"), "{back}");
        assert!(back.contains("writeControl    timeStep;"));
        assert!(!back.contains("ORION: INT-17"));
    }

    #[test]
    fn test_int_17_full_fields_every_m_steps_and_adjustable_time_step() {
        let mut p = plan();
        p.full_field_every = Some(250);
        assert!(apply(CONTROL, &p).unwrap().contains("writeInterval   250;"));
        let adj = CONTROL.replace("writeFormat", "adjustTimeStep yes;\nwriteFormat");
        let out = apply(&adj, &plan()).unwrap();
        assert!(out.contains("writeControl    adjustableRunTime;"), "{out}");
        assert!(out.contains("writeInterval   0.1;"), "{out}");
    }

    #[test]
    fn test_int_17_refusals_name_the_fix_and_a_users_entry_is_kept() {
        let mut p = plan();
        p.slices[0].normal = [0.0; 3];
        assert!(check(&p).unwrap_err().contains("normal of 0 0 0"));
        let mut p = plan();
        p.every_steps = 0;
        assert!(check(&p).unwrap_err().contains("at least 1 step"));
        let mut p = plan();
        p.fields = vec!["p;U".into()];
        assert!(check(&p).unwrap_err().contains("not a field name"));
        let mut p = plan();
        p.slices.push(p.slices[0].clone());
        assert!(check(&p).unwrap_err().contains("listed twice"));
        assert!(check(&InSituPlan {
            slices: vec![],
            ..plan()
        })
        .unwrap_err()
        .contains("No slice"));
        let theirs = format!(
            "{CONTROL}functions\n{{\n    inSituSlices\n    {{\n        type probes;\n    }}\n}}\n"
        );
        assert!(apply(&theirs, &plan())
            .unwrap_err()
            .contains("did not write"));
        assert!(restore(&theirs).is_none());
        assert!(apply("application x;\n", &plan())
            .unwrap_err()
            .contains("no endTime"));
    }
}
