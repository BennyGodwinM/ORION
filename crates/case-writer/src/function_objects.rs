//! PHY-21: the function objects the user picks from a list in Case Setup, beyond the forces and
//! force coefficients (`forces_function_object`, `dict_writer::append_force_coeffs_function_object`,
//! switched by "Monitor forces and moments"): probes, residuals, field averaging and surface
//! sampling, and (MON-07) the minimum and maximum of each solved field.
//!
//! Each is written into `system/controlDict`'s `functions { }` block under a fixed name, carrying
//! `OWNER_MARKER`, and rewritten (or removed when deselected) on every Solve. An entry of the
//! same name the user wrote themselves (no marker) is left alone and not duplicated.
//!
//! **Version dialects.** Probes, `fieldAverage` and `surfaces` are written the same way for
//! OpenFOAM v2406 and OpenFOAM 11 (list-form `surfaces`, `probeLocations`, per-field
//! `mean`/`prime2Mean`/`base`). The residuals object is not: v2406 names it `solverInfo` and
//! OpenFOAM 11 names it `residuals`. The case writer does not know which installation will run
//! the case, so it writes the v2406 name, and the run start (`run_control::session`) sets the
//! name for the installation it starts with (`set_residuals_type`).

use std::path::Path;

/// The marker line every function object this module writes carries.
pub const OWNER_MARKER: &str = "// ORION: PHY-21 function object (rewritten on Solve)";

/// `OWNER_MARKER` as entries written before the rename to ORION (StokesFOAM) carry it: still
/// this module's, so they are rewritten (with the new marker) like any other.
pub const LEGACY_OWNER_MARKER: &str = "// StokesFOAM: PHY-21 function object (rewritten on Solve)";

fn is_owner_line(line: &str) -> bool {
    let line = line.trim();
    line == OWNER_MARKER || line == LEGACY_OWNER_MARKER
}

/// The entry names (also the `postProcessing/<name>` output folders).
pub const PROBES_ENTRY: &str = "probes";
pub const RESIDUALS_ENTRY: &str = "residuals";
pub const FIELD_AVERAGE_ENTRY: &str = "fieldAverage1";
pub const SURFACES_ENTRY: &str = "surfaces";
/// MON-07: the minimum and maximum of each solved field (`run_control::field_min_max` reads it).
pub const FIELD_MIN_MAX_ENTRY: &str = "fieldMinMax1";

/// MON-06: one `surfaceFieldValue` entry per Inlet/Outlet patch, `surfaceAverage_<patch>`
/// (the output folder `postProcessing/surfaceAverage_<patch>`).
pub const SURFACE_AVERAGE_PREFIX: &str = "surfaceAverage_";

const ALL_ENTRIES: [&str; 5] = [
    PROBES_ENTRY,
    RESIDUALS_ENTRY,
    FIELD_AVERAGE_ENTRY,
    SURFACES_ENTRY,
    FIELD_MIN_MAX_ENTRY,
];

/// Which OpenFOAM dialect the residuals object is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidualsDialect {
    /// ESI OpenFOAM v2406: `type solverInfo;`.
    SolverInfo,
    /// OpenFOAM Foundation 11: `type residuals;`.
    Residuals,
}

impl ResidualsDialect {
    fn type_name(self) -> &'static str {
        match self {
            Self::SolverInfo => "solverInfo",
            Self::Residuals => "residuals",
        }
    }
}

/// The selected function objects, resolved to what is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FunctionObjectsConfig {
    /// Probe points, metres; `None` = probes not selected.
    pub probes: Option<Vec<[f64; 3]>>,
    /// The fields whose residuals are written; `None` = residuals not selected.
    pub residual_fields: Option<Vec<String>>,
    /// Time-average p and U.
    pub field_average: bool,
    /// PHY-03: the simulated time (s) the averaging starts at (`timeStart`); `None` averages
    /// from the first step. An LES case also averages the fluctuations of U (`prime2Mean`).
    pub field_average_start: Option<f64>,
    /// The patches p and U are sampled on (VTK surfaces); `None` = not selected.
    pub surface_patches: Option<Vec<String>>,
    /// MON-07: the fields whose minimum and maximum are written every iteration; `None` = not
    /// selected.
    pub min_max_fields: Option<Vec<String>>,
    /// MON-06: the patches whose area-averaged p and U are written every iteration; `None` =
    /// not selected.
    pub surface_average_patches: Option<Vec<String>>,
}

fn vector_text(v: [f64; 3]) -> String {
    crate::forces_function_object::vector_text(v)
}

fn entry_text(name: &str, body_lines: &[String]) -> String {
    let mut text = format!("    {name}\n    {{\n        {OWNER_MARKER}\n");
    for line in body_lines {
        text.push_str("        ");
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("    }\n");
    text
}

/// The `probes` entry.
pub fn probes_text(points: &[[f64; 3]]) -> String {
    let mut lines = vec![
        "type            probes;".to_string(),
        "libs            (\"libsampling.so\");".to_string(),
        "fields          (p U);".to_string(),
        "probeLocations".to_string(),
        "(".to_string(),
    ];
    for p in points {
        lines.push(format!("    {}", vector_text(*p)));
    }
    lines.push(");".to_string());
    lines.push("writeControl    timeStep;".to_string());
    lines.push("writeInterval   1;".to_string());
    entry_text(PROBES_ENTRY, &lines)
}

/// The residuals entry, for `dialect`.
pub fn residuals_text(fields: &[String], dialect: ResidualsDialect) -> String {
    let lines = vec![
        format!("type            {};", dialect.type_name()),
        "libs            (\"libutilityFunctionObjects.so\");".to_string(),
        format!("fields          ({});", fields.join(" ")),
        "writeControl    timeStep;".to_string(),
        "writeInterval   1;".to_string(),
    ];
    entry_text(RESIDUALS_ENTRY, &lines)
}

/// The `fieldAverage` entry: the running mean of U and p.
pub fn field_average_text() -> String {
    field_average_text_from(None)
}

/// The `fieldAverage` entry averaging from simulated time `start` (s) on (`timeStart`), also
/// the fluctuations of U (`prime2Mean`: the resolved Reynolds stresses) when a start is given.
pub fn field_average_text_from(start: Option<f64>) -> String {
    let mut lines = vec![
        "type            fieldAverage;".to_string(),
        "libs            (\"libfieldFunctionObjects.so\");".to_string(),
        "writeControl    writeTime;".to_string(),
    ];
    if let Some(start) = start {
        lines.push(format!("timeStart       {start};"));
    }
    let prime2 = if start.is_some() { "on" } else { "off" };
    lines.extend([
        "fields".to_string(),
        "(".to_string(),
        format!("    U {{ mean on; prime2Mean {prime2}; base time; }}"),
        "    p { mean on; prime2Mean off; base time; }".to_string(),
        ");".to_string(),
    ]);
    entry_text(FIELD_AVERAGE_ENTRY, &lines)
}

/// The `surfaces` entry: p and U on the patches, as VTK, at every write time.
pub fn surfaces_text(patches: &[String]) -> String {
    let lines = vec![
        "type            surfaces;".to_string(),
        "libs            (\"libsampling.so\");".to_string(),
        "writeControl    writeTime;".to_string(),
        "surfaceFormat   vtk;".to_string(),
        "fields          (p U);".to_string(),
        "surfaces".to_string(),
        "(".to_string(),
        // not-ui-text: controlDict text
        "    walls".to_string(),
        "    {".to_string(),
        "        type    patch;".to_string(),
        format!("        patches ({});", patches.join(" ")),
        "    }".to_string(),
        ");".to_string(),
    ];
    entry_text(SURFACES_ENTRY, &lines)
}

/// MON-07: the `fieldMinMax` entry: each field's minimum and maximum (a vector by its
/// magnitude) every iteration, without locations (the plot needs only the values).
pub fn field_min_max_text(fields: &[String]) -> String {
    let lines = vec![
        "type            fieldMinMax;".to_string(),
        "libs            (\"libfieldFunctionObjects.so\");".to_string(),
        format!("fields          ({});", fields.join(" ")),
        "mode            magnitude;".to_string(),
        "location        no;".to_string(),
        "writeControl    timeStep;".to_string(),
        "writeInterval   1;".to_string(),
    ];
    entry_text(FIELD_MIN_MAX_ENTRY, &lines)
}

/// MON-06: the `surfaceFieldValue` entry for `patch`: the area average of p and U on it, every
/// iteration (`postProcessing/surfaceAverage_<patch>/<start>/surfaceFieldValue.dat`).
pub fn surface_average_text(patch: &str) -> String {
    let lines = vec![
        "type            surfaceFieldValue;".to_string(),
        "libs            (\"libfieldFunctionObjects.so\");".to_string(),
        "writeFields     no;".to_string(),
        "log             no;".to_string(),
        "regionType      patch;".to_string(),
        format!("name            {patch};"),
        "operation       areaAverage;".to_string(),
        "fields          (p U);".to_string(),
        "writeControl    timeStep;".to_string(),
        "writeInterval   1;".to_string(),
    ];
    entry_text(&format!("{SURFACE_AVERAGE_PREFIX}{patch}"), &lines)
}

fn is_ours(text: &str, name: &str) -> bool {
    crate::functions_block::functions_entry_body(text, name)
        .is_some_and(|body| body.lines().any(is_owner_line))
}

/// `controlDict` text with this module's entries rewritten for `config`: every entry it wrote
/// earlier is removed, then each selected one is inserted — unless the user has their own entry
/// of that name, which is kept as it is.
pub fn apply_function_objects(text: &str, config: &FunctionObjectsConfig) -> String {
    let mut text = text.to_string();
    for name in ALL_ENTRIES {
        if is_ours(&text, name) {
            text = crate::functions_block::remove_functions_entry(&text, name);
        }
    }
    // MON-06: the surface-average entries written earlier (one per patch, so by prefix).
    for name in crate::functions_block::functions_entry_names(&text) {
        if name.starts_with(SURFACE_AVERAGE_PREFIX) && is_ours(&text, &name) {
            text = crate::functions_block::remove_functions_entry(&text, &name);
        }
    }
    let present = crate::functions_block::functions_entry_names(&text);
    let add = |text: String, name: &str, entry: String| {
        if present.iter().any(|n| n == name) {
            text
        } else {
            crate::functions_block::insert_or_append_functions_entry(text, &entry)
        }
    };
    if let Some(points) = &config.probes {
        text = add(text, PROBES_ENTRY, probes_text(points));
    }
    if let Some(fields) = &config.residual_fields {
        text = add(
            text,
            RESIDUALS_ENTRY,
            residuals_text(fields, ResidualsDialect::SolverInfo),
        );
    }
    if config.field_average {
        text = add(
            text,
            FIELD_AVERAGE_ENTRY,
            field_average_text_from(config.field_average_start),
        );
    }
    if let Some(patches) = &config.surface_patches {
        text = add(text, SURFACES_ENTRY, surfaces_text(patches));
    }
    if let Some(fields) = &config.min_max_fields {
        text = add(text, FIELD_MIN_MAX_ENTRY, field_min_max_text(fields));
    }
    for patch in config.surface_average_patches.iter().flatten() {
        text = add(
            text,
            &format!("{SURFACE_AVERAGE_PREFIX}{patch}"),
            surface_average_text(patch),
        );
    }
    text
}

/// MON-06: the probe points of the `probes` entry in `text` (ours or the user's); `None` when
/// there is no such entry or it has no `probeLocations` list.
pub fn probe_points_in(text: &str) -> Option<Vec<[f64; 3]>> {
    let body = crate::functions_block::functions_entry_body(text, PROBES_ENTRY)?;
    let (_, list) = probe_list_span(body)?;
    Some(parse_points(list))
}

/// The `( ... )` text of the `probeLocations` list, with the index just after its `)`.
fn probe_list_span(body: &str) -> Option<(usize, &str)> {
    let key = body.find("probeLocations")?;
    let open = key + body[key..].find('(')?;
    let mut depth = 0i32;
    for (i, c) in body[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((open + i + 1, &body[open + 1..open + i]));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_points(list: &str) -> Vec<[f64; 3]> {
    list.split('(')
        .filter_map(|group| {
            let inner = group.split(')').next()?;
            let v: Vec<f64> = inner
                .split_whitespace()
                .map(|t| t.parse().ok())
                .collect::<Option<_>>()?;
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        })
        .collect()
}

/// MON-06: `text` with the `probes` entry's points set to `points`: an existing entry (ours or
/// the user's) keeps everything but its `probeLocations` list; with none, one of ours is added.
/// With no points an entry of ours is removed and the user's is left with an empty list.
pub fn with_probe_points(text: &str, points: &[[f64; 3]]) -> String {
    let existing = crate::functions_block::functions_entry_body(text, PROBES_ENTRY);
    let Some(body) = existing else {
        return if points.is_empty() {
            text.to_string()
        } else {
            crate::functions_block::insert_or_append_functions_entry(
                text.to_string(),
                &probes_text(points),
            )
        };
    };
    if points.is_empty() && body.lines().any(is_owner_line) {
        return crate::functions_block::remove_functions_entry(text, PROBES_ENTRY);
    }
    let Some((end, _)) = probe_list_span(body) else {
        return text.to_string();
    };
    let key = body.find("probeLocations").unwrap_or(0);
    let list: String = points
        .iter()
        .map(|p| format!("            {}\n", vector_text(*p)))
        .collect();
    let new_body = format!(
        // not-ui-text: controlDict text
        "{}probeLocations\n        (\n{list}        ){}",
        &body[..key],
        &body[end..]
    );
    text.replacen(body, &new_body, 1)
}

/// Rewrites the case's `system/controlDict` for `config` (`apply_function_objects`).
pub fn write_function_objects(
    case_dir: &Path,
    config: &FunctionObjectsConfig,
) -> std::io::Result<()> {
    let path = case_dir.join("system/controlDict");
    let text = std::fs::read_to_string(&path)?;
    let new_text = apply_function_objects(&text, config);
    if new_text != text {
        std::fs::write(&path, new_text)?;
    }
    Ok(())
}

/// `text` with the residuals entry this module wrote set to `dialect`'s type name. Text with no
/// such entry (residuals not selected, or the user's own) is returned unchanged.
pub fn set_residuals_type_in(text: &str, dialect: ResidualsDialect) -> String {
    let Some(body) = crate::functions_block::functions_entry_body(text, RESIDUALS_ENTRY) else {
        return text.to_string();
    };
    if !body.lines().any(is_owner_line) {
        return text.to_string();
    }
    let new_body: String = body
        .split_inclusive('\n')
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            if words.first() == Some(&"type") {
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                let newline = if line.ends_with('\n') { "\n" } else { "" };
                // not-ui-text: controlDict text
                format!("{indent}type            {};{newline}", dialect.type_name())
            } else {
                line.to_string()
            }
        })
        .collect();
    text.replacen(body, &new_body, 1)
}

/// Sets the residuals entry's type in the case's `controlDict` for the installation about to
/// run it. A case with no `controlDict` is left alone (the run's own checks name that).
pub fn set_residuals_type(case_dir: &Path, dialect: ResidualsDialect) -> std::io::Result<()> {
    let path = case_dir.join("system/controlDict");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let new_text = set_residuals_type_in(&text, dialect);
    if new_text != text {
        std::fs::write(&path, new_text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL: &str = "application simpleFoam;\nendTime 100;\n";

    fn all_selected() -> FunctionObjectsConfig {
        FunctionObjectsConfig {
            probes: Some(vec![[0.1, 0.0, 0.0], [0.2, 0.0, 0.05]]),
            residual_fields: Some(vec!["p".into(), "U".into(), "k".into(), "omega".into()]),
            field_average: true,
            field_average_start: None,
            surface_patches: Some(vec!["wing".into(), "flap".into()]),
            min_max_fields: Some(vec!["p".into(), "U".into(), "k".into()]),
            surface_average_patches: Some(vec!["inlet".into(), "outlet".into()]),
        }
    }

    fn body<'a>(text: &'a str, name: &str) -> &'a str {
        crate::functions_block::functions_entry_body(text, name)
            .unwrap_or_else(|| panic!("{name} missing from {text}"))
    }

    /// PHY-21.1: every selected function object is in controlDict, once, with its type.
    #[test]
    fn test_phy_21_1_every_selected_object_is_written() {
        let text = apply_function_objects(CONTROL, &all_selected());
        assert!(text.starts_with(CONTROL), "{text}");
        assert_eq!(text.matches("\nfunctions\n").count(), 1, "{text}");
        for (name, ty) in [
            (PROBES_ENTRY, "type            probes;"),
            (RESIDUALS_ENTRY, "type            solverInfo;"),
            (FIELD_AVERAGE_ENTRY, "type            fieldAverage;"),
            (SURFACES_ENTRY, "type            surfaces;"),
            (FIELD_MIN_MAX_ENTRY, "type            fieldMinMax;"),
        ] {
            let b = body(&text, name);
            assert!(b.contains(ty), "{name}: {b}");
            assert!(b.contains(OWNER_MARKER), "{name}: {b}");
        }
        assert!(body(&text, PROBES_ENTRY).contains("(0.2 0 0.05)"));
        assert!(body(&text, RESIDUALS_ENTRY).contains("fields          (p U k omega);"));
        assert!(body(&text, SURFACES_ENTRY).contains("patches (wing flap);"));
        assert!(body(&text, FIELD_MIN_MAX_ENTRY).contains("fields          (p U k);"));
        // Rewriting is idempotent: no duplicates.
        let again = apply_function_objects(&text, &all_selected());
        assert_eq!(again, text);
    }

    /// PHY-21: a deselected object is removed; the user's own same-named entry is kept and not
    /// duplicated; the forces objects are untouched.
    #[test]
    fn test_phy_21_deselect_removes_only_ours() {
        let text = apply_function_objects(CONTROL, &all_selected());
        let text = crate::functions_block::insert_or_append_functions_entry(
            text,
            "    wing_forces\n    {\n        type forces;\n    }\n",
        );
        let none = apply_function_objects(&text, &FunctionObjectsConfig::default());
        for name in ALL_ENTRIES {
            assert!(
                crate::functions_block::functions_entry_body(&none, name).is_none(),
                "{name}: {none}"
            );
        }
        assert!(none.contains("wing_forces"), "{none}");

        let users = format!("{CONTROL}functions\n{{\n    probes\n    {{\n        type probes;\n        fields (T);\n    }}\n}}\n");
        let out = apply_function_objects(&users, &all_selected());
        assert_eq!(out.matches("    probes\n").count(), 1, "{out}");
        assert!(body(&out, PROBES_ENTRY).contains("fields (T);"));
        // Nothing of ours to remove when deselected: theirs stays.
        let out = apply_function_objects(&users, &FunctionObjectsConfig::default());
        assert_eq!(out, users);
    }

    /// PHY-21: the residuals object's type is set for the installation that runs the case —
    /// `solverInfo` for v2406, `residuals` for OpenFOAM 11 — and nothing else changes.
    #[test]
    fn test_phy_21_residuals_type_follows_the_version() {
        let text = apply_function_objects(CONTROL, &all_selected());
        let v11 = set_residuals_type_in(&text, ResidualsDialect::Residuals);
        assert!(body(&v11, RESIDUALS_ENTRY).contains("type            residuals;"));
        assert!(!v11.contains("solverInfo"), "{v11}");
        assert_eq!(v11.lines().count(), text.lines().count());
        let back = set_residuals_type_in(&v11, ResidualsDialect::SolverInfo);
        assert_eq!(back, text);
        // A user's own residuals entry is not touched.
        let users = format!(
            "{CONTROL}functions\n{{\n    residuals\n    {{\n        type solverInfo;\n    }}\n}}\n"
        );
        assert_eq!(
            set_residuals_type_in(&users, ResidualsDialect::Residuals),
            users
        );
    }

    /// MON-06: probes are read from and set in the entry; the rest of the entry (and a user's
    /// own entry) is kept; the last probe removed from ours removes the entry.
    #[test]
    fn test_mon_06_probe_points_are_read_and_set_in_place() {
        let text = apply_function_objects(CONTROL, &all_selected());
        assert_eq!(
            probe_points_in(&text).unwrap(),
            vec![[0.1, 0.0, 0.0], [0.2, 0.0, 0.05]]
        );
        let more = with_probe_points(&text, &[[0.1, 0.0, 0.0], [0.2, 0.0, 0.05], [1.0, 2.0, 3.0]]);
        assert_eq!(probe_points_in(&more).unwrap().len(), 3);
        let b = body(&more, PROBES_ENTRY);
        assert!(
            b.contains("writeInterval   1;") && b.contains("fields          (p U);"),
            "{b}"
        );
        assert!(b.contains(OWNER_MARKER));
        assert!(more.contains("surfaces"), "other entries stay");
        assert!(!more.contains(")\n;"), "the list closes with );");
        let one = with_probe_points(&more, &[[1.0, 2.0, 3.0]]);
        assert_eq!(probe_points_in(&one).unwrap(), vec![[1.0, 2.0, 3.0]]);
        let none = with_probe_points(&one, &[]);
        assert!(probe_points_in(&none).is_none(), "{none}");
        // None to some: an entry of ours is added.
        let added = with_probe_points(CONTROL, &[[0.5, 0.0, 0.0]]);
        assert_eq!(probe_points_in(&added).unwrap(), vec![[0.5, 0.0, 0.0]]);
        assert!(body(&added, PROBES_ENTRY).contains(OWNER_MARKER));
        // A user's own entry is edited in place, never removed.
        let users = format!(
            "{CONTROL}functions\n{{\n    probes\n    {{\n        type probes;\n        fields (T);\n        probeLocations ( (1 1 1) );\n    }}\n}}\n"
        );
        let edited = with_probe_points(&users, &[[2.0, 2.0, 2.0], [3.0, 3.0, 3.0]]);
        assert_eq!(probe_points_in(&edited).unwrap().len(), 2);
        assert!(body(&edited, PROBES_ENTRY).contains("fields (T);"));
        let emptied = with_probe_points(&users, &[]);
        assert_eq!(probe_points_in(&emptied).unwrap(), Vec::<[f64; 3]>::new());
    }

    /// MON-06: one surfaceFieldValue entry per patch, rewritten (not duplicated) on the next
    /// write and removed when deselected; the user's own entry of the same name is kept.
    #[test]
    fn surface_averages_are_one_entry_per_patch_and_follow_the_selection() {
        let config = FunctionObjectsConfig {
            surface_average_patches: Some(vec!["inlet".into(), "outlet".into()]),
            ..Default::default()
        };
        let once = apply_function_objects(CONTROL, &config);
        for patch in ["inlet", "outlet"] {
            let body = crate::functions_block::functions_entry_body(
                &once,
                &format!("surfaceAverage_{patch}"),
            )
            .unwrap_or_else(|| panic!("{patch} missing:\n{once}"));
            for line in [
                "type            surfaceFieldValue;",
                "regionType      patch;",
                &format!("name            {patch};"),
                "operation       areaAverage;",
                "fields          (p U);",
            ] {
                assert!(body.contains(line), "{line}:\n{body}");
            }
        }
        assert_eq!(apply_function_objects(&once, &config), once, "stable");
        // One patch fewer drops that patch's entry only.
        let fewer = FunctionObjectsConfig {
            surface_average_patches: Some(vec!["outlet".into()]),
            ..Default::default()
        };
        let text = apply_function_objects(&once, &fewer);
        assert!(!text.contains("surfaceAverage_inlet") && text.contains("surfaceAverage_outlet"));
        // Deselected: none left.
        let none = apply_function_objects(&text, &FunctionObjectsConfig::default());
        assert!(!none.contains("surfaceAverage_"), "{none}");
    }
}
