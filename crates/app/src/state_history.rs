//! not-ui-text-file: change history field names and values, saved and matched by case_snapshots
//! Issue #49 / TOR-06-euXu5ZG: the change-history entries for edits outside Case Setup — the
//! geometry (import, repair, wrap), named patches, the domain, refinement boxes, the material
//! point, the mesh settings, and the core count — each with its field, old value, new value, and
//! timestamp, in the order they were made.
//!
//! Case Setup records its own field edits (`CaseSetupWizard::take_pending_history`, the only
//! entries a suppression can leave out of a replay); a mesh run records its resolution
//! (`mesh_resolution`) and an override its justification. Those are not repeated here. The
//! entries made here have their own kind (`PROJECT_EDIT_KIND`), so the History & Trust replay,
//! which rebuilds Case Setup values, never takes them for Case Setup fields.
//!
//! Every value is a short sentence a person reads in the History & Trust table: never a path
//! (a project folder holds a user name — Security Baseline) and never raw JSON.

use crate::project_state::ProjectState;
use crate::screens::geometry_workspace::{count_of, open_edge_loops_text};
use change_history::ChangeEntry;
use meshing::refinement_zone::{RefinementZone, ZoneShape};
use study::{Parameter, ParameterSet, StudyMatrix};

/// The kind of every entry made here.
pub const PROJECT_EDIT_KIND: &str = "project_edit";

/// What a field reads when it has no value (nothing imported, a patch that does not exist).
const NONE: &str = "—";

/// The suffix of a value that is still the geometry-derived default.
const DERIVED: &str = " (geometry-derived default)";

/// Said of a geometry that kept its name and size but is a different surface (a same-name
/// re-import after the file changed).
const DIFFERENT_GEOMETRY: &str = " (different geometry)";

/// The field of the one entry a patch rename makes.
const PATCH_NAME_FIELD: &str = "Patch name";

fn number(v: f64) -> String {
    format!("{v}")
}

/// INT-07: the size of the geometry, so a CAD file that changed one dimension (with the same
/// triangle count) still shows as a change.
fn extent_text(mesh: &geometry::mesh::TriangleMesh) -> String {
    if mesh.vertices.is_empty() {
        return "no extent".to_string();
    }
    let b = mesh.bounding_box();
    let round = |v: f32| format!("{}", (f64::from(v) * 1000.0).round() / 1000.0);
    format!(
        "extent {} x {} x {}",
        round(b.extent(0)),
        round(b.extent(1)),
        round(b.extent(2))
    )
}

fn point(p: [f32; 3]) -> String {
    format!("({}, {}, {})", p[0], p[1], p[2])
}

fn point64(p: [f64; 3]) -> String {
    format!("({}, {}, {})", p[0], p[1], p[2])
}

/// A refinement zone as a person reads it: its shape, its numbers and its level. A closed
/// surface is named by its file name only — the folder it came from (the user's own) is never
/// recorded.
pub fn zone_label(zone: &RefinementZone) -> String {
    let level = zone.level;
    match &zone.shape {
        ZoneShape::Box { min, max } => format!(
            "Box, min {}, max {}, level {level}",
            point64(*min),
            point64(*max)
        ),
        ZoneShape::Sphere { centre, radius } => format!(
            "Sphere, centre {}, radius {}, level {level}",
            point64(*centre),
            number(*radius)
        ),
        ZoneShape::Cylinder {
            point1,
            point2,
            radius,
        } => format!(
            "Cylinder, from {} to {}, radius {}, level {level}",
            point64(*point1),
            point64(*point2),
            number(*radius)
        ),
        ZoneShape::ClosedSurface { source } => format!(
            "Closed surface {}, level {level}",
            source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "surface".to_string())
        ),
    }
}

/// One recorded thing in a state: a single value, or an ordered list of them (refinement boxes
/// and zones, whose indexes shift when one is deleted).
enum Section {
    Scalar(String),
    List(Vec<String>),
}

/// Every recorded section of `state`, keyed by the name the history shows, in the order the user
/// meets them on screen (geometry first).
fn sections(state: &ProjectState) -> Vec<(String, Section)> {
    let g = &state.geometry;
    let m = &state.mesh;
    let scalar = |key: &str, value: String| (key.to_string(), Section::Scalar(value));
    let mut out = Vec::new();
    let geometry = match &g.imported_mesh {
        None => NONE.to_string(),
        Some(mesh) => format!(
            "{} · {} · {} · {}",
            g.imported_file_name.as_deref().unwrap_or("geometry"),
            count_of(mesh.triangles.len(), "triangle", "triangles"),
            extent_text(mesh),
            open_edge_loops_text(g.watertight_loop_count)
        ),
    };
    out.push(scalar("Geometry", geometry));
    for patch in &g.patches.patches {
        out.push(scalar(
            &format!("Patch '{}'", patch.name),
            count_of(patch.face_indices.len(), "face", "faces"),
        ));
    }
    out.push(scalar(
        "Domain upstream (chords)",
        number(g.domain.upstream_chords),
    ));
    out.push(scalar(
        "Domain downstream (chords)",
        number(g.domain.downstream_chords),
    ));
    out.push((
        "Refinement box".to_string(),
        Section::List(
            g.refinement_boxes
                .iter()
                .map(|b| {
                    format!(
                        "centre {}, half-extents {}",
                        point(b.center),
                        point(b.half_extents)
                    )
                })
                .collect(),
        ),
    ));
    out.push(scalar("Material point", point(g.material_point)));
    out.push((
        "Geometry transform".to_string(),
        Section::List(g.transforms.iter().map(|t| t.label()).collect()),
    ));

    let s = &m.mesh_settings;
    if let Some(base) = s.base_cell_size {
        let derived = if s.base_cell_size_derived {
            DERIVED
        } else {
            ""
        };
        out.push(scalar("Base cell size", format!("{base}{derived}")));
    }
    for levels in &s.surface_levels {
        let derived = if levels.derived { DERIVED } else { "" };
        out.push(scalar(
            &format!("Surface levels '{}'", levels.patch),
            format!("{}–{}{derived}", levels.min, levels.max),
        ));
    }
    out.push(scalar(
        "Refinement shells",
        match s.shells {
            Some(sh) => format!(
                "{} shells from {} (ratio {})",
                sh.count, sh.inner_distance, sh.growth_ratio
            ),
            None => "off".to_string(),
        },
    ));
    out.push((
        "Refinement zone".to_string(),
        Section::List(s.zones.iter().map(zone_label).collect()),
    ));
    for (i, level) in s.geometry_box_levels.iter().enumerate() {
        if let Some(level) = level {
            out.push(scalar(
                &format!("Refinement box {} level", i + 1),
                level.to_string(),
            ));
        }
    }
    // MSH-03: each snappyHexMesh stage switch is its own named change.
    let on_off = |on: bool| if on { "on" } else { "off" }.to_string();
    out.push(scalar("Castellated mesh", on_off(s.stages.castellated)));
    out.push(scalar("Snap to surface", on_off(s.stages.snap)));
    out.push(scalar("Add boundary layers", on_off(s.stages.add_layers)));
    // MSH-04: the polyDualMesh switch.
    out.push(scalar("Polyhedral cells", on_off(s.polyhedral)));
    // MSH-26 / MSH-27: the rotating zone.
    out.push(scalar(
        "Rotor zone",
        match &s.rotor_zone {
            Some(z) => format!(
                "{} about ({} {} {}), axis ({} {} {}), radius {}, extent {}, {} rad/s",
                z.name,
                z.origin[0],
                z.origin[1],
                z.origin[2],
                z.axis[0],
                z.axis[1],
                z.axis[2],
                z.radius,
                z.extent,
                z.rotation.omega()
            ),
            None => "off".to_string(),
        },
    ));
    // MSH-16: the adaptive refinement controls.
    out.push(scalar(
        "Adaptive refinement",
        match &s.adaptive {
            Some(a) => format!(
                "field {} from {} to {}, every {} step(s), at most {} cells, {} buffer layer(s), \
                 {} level(s), unrefine {}",
                a.field,
                a.lower,
                a.upper,
                a.refine_interval,
                a.max_cells,
                a.buffer_layers,
                a.max_levels,
                a.unrefine_below
                    .map_or("off".to_string(), |l| format!("below {l}")),
            ),
            None => "off".to_string(),
        },
    ));
    // MSH-28 / MSH-29: each rotating AMI zone is its own named entry.
    for (i, a) in s.ami_zones.iter().enumerate() {
        let z = &a.zone;
        out.push(scalar(
            &format!("Rotating zone {} (AMI)", i + 1),
            format!(
                "{} about ({} {} {}), axis ({} {} {}), radius {}, extent {}, {} rad/s, \
                 interface level {}",
                z.name,
                z.origin[0],
                z.origin[1],
                z.origin[2],
                z.axis[0],
                z.axis[1],
                z.axis[2],
                z.radius,
                z.extent,
                z.rotation.omega(),
                a.interface_level
            ),
        ));
    }
    let l = &s.layers;
    out.push(scalar("Layers", l.n_surface_layers.to_string()));
    out.push(scalar("Layer expansion ratio", number(l.expansion_ratio)));
    out.push(scalar(
        "Final layer thickness",
        number(l.final_layer_thickness),
    ));
    out.push(scalar("Minimum layer thickness", number(l.min_thickness)));
    // MSH-13: the y-plus first layer (absolute sizes) or relative sizes.
    out.push(scalar(
        "First layer thickness",
        l.first_layer_thickness_m
            .map_or("relative to the cell".to_string(), |t| {
                format!("{} m", number(t))
            }),
    ));
    if let Some(cores) = m.num_cores {
        out.push(scalar("Core count", cores.to_string()));
    }
    out
}

/// `(field, old, new)` for a list that changed. With the same number of items they are compared
/// place by place (a box moved or resized); otherwise by value, so deleting item 1 of three says
/// "item 1 removed" and not "items 1, 2 and 3 changed", and an added item says so.
fn list_changes(label: &str, before: &[String], after: &[String]) -> Vec<(String, String, String)> {
    let name = |i: usize| format!("{label} {}", i + 1);
    if before.len() == after.len() {
        return before
            .iter()
            .zip(after)
            .enumerate()
            .filter(|(_, (b, a))| b != a)
            .map(|(i, (b, a))| (name(i), b.clone(), a.clone()))
            .collect();
    }
    let mut unmatched_after: Vec<(usize, &String)> = after.iter().enumerate().collect();
    let mut out = Vec::new();
    for (i, b) in before.iter().enumerate() {
        match unmatched_after.iter().position(|(_, a)| *a == b) {
            Some(p) => {
                unmatched_after.remove(p);
            }
            None => out.push((name(i), b.clone(), NONE.to_string())),
        }
    }
    for (j, a) in unmatched_after {
        out.push((name(j), NONE.to_string(), a.clone()));
    }
    out
}

/// Patches renamed between two states: same faces, other name (`(old, new)`).
fn renamed_patches(before: &ProjectState, after: &ProjectState) -> Vec<(String, String)> {
    let has = |state: &ProjectState, name: &str| {
        state
            .geometry
            .patches
            .patches
            .iter()
            .any(|p| p.name == name)
    };
    let mut out = Vec::new();
    for old in &before.geometry.patches.patches {
        if has(after, &old.name) || old.face_indices.is_empty() {
            continue;
        }
        let new = after.geometry.patches.patches.iter().find(|p| {
            !has(before, &p.name)
                && p.face_indices == old.face_indices
                && !out.iter().any(|(_, n): &(String, String)| *n == p.name)
        });
        if let Some(new) = new {
            out.push((old.name.clone(), new.name.clone()));
        }
    }
    out
}

/// Whether two states hold different surfaces (their text can still read the same).
fn geometry_differs(before: &ProjectState, after: &ProjectState) -> bool {
    match (
        &before.geometry.imported_mesh,
        &after.geometry.imported_mesh,
    ) {
        (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b) && a != b,
        _ => false,
    }
}

/// What a parameter, factor or case that does not exist reads (PHY-35).
const NO_ITEM: &str = "(none)";

/// A parameter as one sentence: `Angle of attack (alpha) = 4 deg, range -10 to 20 deg`, with the
/// expression that sets it when it has one.
fn parameter_text(p: &Parameter) -> String {
    let mut text = format!(
        "{} = {}, range {}",
        p.kind.label(),
        p.kind.with_unit(p.value),
        p.range_text()
    );
    if let Some(expr) = &p.expression {
        text.push_str(&format!(", set by {expr}"));
    }
    text
}

/// PHY-35: the entries for the parameters section. A parameter added or removed is one entry
/// (`Parameter alpha`); a parameter that stayed has one entry per changed attribute (type, value,
/// minimum, maximum, expression), each value with its unit.
fn parameter_changes(
    before: &ParameterSet,
    after: &ParameterSet,
    timestamp: &str,
) -> Vec<ChangeEntry> {
    let mut out = Vec::new();
    // PHY-33: the warm-start switch.
    if before.warm_start != after.warm_start {
        let on_off = |on: bool| if on { "on" } else { "off" }.to_string();
        out.push(entry(
            "Study warm start".to_string(),
            on_off(before.warm_start),
            on_off(after.warm_start),
            timestamp,
        ));
    }
    let mut names: Vec<&str> = after.parameters.iter().map(|p| p.name.as_str()).collect();
    for p in &before.parameters {
        if after.get(&p.name).is_none() {
            names.push(&p.name);
        }
    }
    for name in names {
        let field = format!("Parameter {name}");
        match (before.get(name), after.get(name)) {
            (None, Some(new)) => out.push(entry(
                field,
                NO_ITEM.to_string(),
                parameter_text(new),
                timestamp,
            )),
            (Some(old), None) => out.push(entry(
                field,
                parameter_text(old),
                NO_ITEM.to_string(),
                timestamp,
            )),
            (Some(old), Some(new)) => {
                let mut attribute = |what: &str, o: String, n: String| {
                    if o != n {
                        out.push(entry(format!("{field} {what}"), o, n, timestamp));
                    }
                };
                attribute("type", old.kind.label().into(), new.kind.label().into());
                attribute(
                    "value",
                    old.kind.with_unit(old.value),
                    new.kind.with_unit(new.value),
                );
                attribute(
                    "minimum",
                    old.kind.with_unit(old.min),
                    new.kind.with_unit(new.min),
                );
                attribute(
                    "maximum",
                    old.kind.with_unit(old.max),
                    new.kind.with_unit(new.max),
                );
                attribute(
                    "expression",
                    old.expression.clone().unwrap_or_else(|| NO_ITEM.into()),
                    new.expression.clone().unwrap_or_else(|| NO_ITEM.into()),
                );
            }
            (None, None) => {}
        }
    }
    out
}

fn matrix_type(matrix: &Option<StudyMatrix>) -> String {
    match matrix {
        None => NO_ITEM.to_string(),
        Some(StudyMatrix::FullFactorial { .. }) => "Full factorial".to_string(),
        Some(StudyMatrix::OneAtATime { .. }) => "One factor at a time".to_string(),
        Some(StudyMatrix::Explicit { .. }) => "Explicit list of cases".to_string(),
    }
}

fn matrix_factors(matrix: &Option<StudyMatrix>) -> &[study::Factor] {
    match matrix {
        Some(StudyMatrix::FullFactorial { factors })
        | Some(StudyMatrix::OneAtATime { factors }) => factors,
        _ => &[],
    }
}

/// `alpha = 4 deg, flap = 20 deg` for one explicit case (`baseline` when it sets nothing).
fn case_label(
    case: &std::collections::BTreeMap<String, f64>,
    before: &ParameterSet,
    after: &ParameterSet,
) -> String {
    if case.is_empty() {
        return "baseline".to_string();
    }
    case.iter()
        .map(
            |(name, v)| match after.get(name).or_else(|| before.get(name)) {
                Some(p) => format!("{name} = {}", p.kind.with_unit(*v)),
                None => format!("{name} = {}", study::parameters::format_number(*v)),
            },
        )
        .collect::<Vec<_>>()
        .join(", ")
}

/// PHY-35: the entries for the study matrix section: its type, each factor (by the parameter it
/// varies) and each explicit case (by position), with values in the parameter's unit.
fn matrix_changes(
    before: &(ParameterSet, Option<StudyMatrix>),
    after: &(ParameterSet, Option<StudyMatrix>),
    timestamp: &str,
) -> Vec<ChangeEntry> {
    let (set_b, mb) = before;
    let (set_a, ma) = after;
    let mut out = Vec::new();
    let (tb, ta) = (matrix_type(mb), matrix_type(ma));
    if tb != ta {
        out.push(entry("Study matrix type".to_string(), tb, ta, timestamp));
    }
    let factor_text = |f: &study::Factor| {
        let unit = match set_a.get(&f.parameter).or_else(|| set_b.get(&f.parameter)) {
            Some(p) if !p.unit().is_empty() => format!(" {}", p.unit()),
            _ => String::new(),
        };
        let values = f
            .values
            .iter()
            .map(|v| study::parameters::format_number(*v))
            .collect::<Vec<_>>()
            .join(", ");
        if values.is_empty() {
            "no values".to_string()
        } else {
            format!("{values}{unit}")
        }
    };
    let (fb, fa) = (matrix_factors(mb), matrix_factors(ma));
    let mut names: Vec<&str> = fa.iter().map(|f| f.parameter.as_str()).collect();
    for f in fb {
        if !fa.iter().any(|g| g.parameter == f.parameter) {
            names.push(&f.parameter);
        }
    }
    for name in names {
        let old = fb.iter().find(|f| f.parameter == name).map(factor_text);
        let new = fa.iter().find(|f| f.parameter == name).map(factor_text);
        if old != new {
            out.push(entry(
                format!("Study factor {name}"),
                old.unwrap_or_else(|| NO_ITEM.to_string()),
                new.unwrap_or_else(|| NO_ITEM.to_string()),
                timestamp,
            ));
        }
    }
    let cases = |m: &Option<StudyMatrix>| -> Vec<String> {
        match m {
            Some(StudyMatrix::Explicit { cases, .. }) => {
                cases.iter().map(|c| case_label(c, set_b, set_a)).collect()
            }
            _ => Vec::new(),
        }
    };
    for (field, o, n) in list_changes("Study case", &cases(mb), &cases(ma)) {
        out.push(entry(
            field,
            if o == NONE { NO_ITEM.to_string() } else { o },
            if n == NONE { NO_ITEM.to_string() } else { n },
            timestamp,
        ));
    }
    out
}

fn entry(field: String, old_value: String, new_value: String, timestamp: &str) -> ChangeEntry {
    ChangeEntry {
        timestamp: timestamp.to_string(),
        kind: PROJECT_EDIT_KIND.to_string(),
        description: format!("{field}: {old_value} → {new_value}"),
        justification: None,
        field: Some(field),
        old_value: Some(old_value),
        new_value: Some(new_value),
        ..ChangeEntry::default()
    }
}

/// The entries for going from `before` to `after`: one per field whose value changed, in the
/// order the fields are shown (a field added or removed reads "—" on the side it is missing).
/// A patch rename is one entry; deleting a box or zone is one entry, not one per later item.
pub fn changes(before: &ProjectState, after: &ProjectState, timestamp: &str) -> Vec<ChangeEntry> {
    let sb = sections(before);
    let sa = sections(after);
    let lookup = |list: &'_ [(String, Section)], key: &str| -> Option<usize> {
        list.iter().position(|(k, _)| k == key)
    };
    // Keys in `after`'s order, then any that only `before` had (removed ones).
    let mut order: Vec<&String> = sa.iter().map(|(k, _)| k).collect();
    for (key, _) in &sb {
        if lookup(&sa, key).is_none() {
            order.push(key);
        }
    }
    let renames = renamed_patches(before, after);
    let boxes_resized =
        before.geometry.refinement_boxes.len() != after.geometry.refinement_boxes.len();
    // A geometry-derived default following the geometry is not an edit; an edit is a change to
    // or from a value the user set.
    let user_set = |v: Option<&String>| v.is_some_and(|v| !v.ends_with(DERIVED));
    let mut out = Vec::new();
    for key in order {
        if let Some((old, new)) = renames
            .iter()
            .find(|(old, new)| key == &format!("Patch '{old}'") || key == &format!("Patch '{new}'"))
        {
            // The rename is one entry, made where the new name would have been listed.
            if key == &format!("Patch '{new}'") {
                out.push(entry(
                    PATCH_NAME_FIELD.to_string(),
                    old.clone(),
                    new.clone(),
                    timestamp,
                ));
            }
            continue;
        }
        // Adding or deleting a box shifts the numbers of the boxes after it; their levels
        // follow their boxes, which is not an edit.
        if boxes_resized && key.starts_with("Refinement box ") && key.ends_with(" level") {
            continue;
        }
        let old = lookup(&sb, key).map(|i| &sb[i].1);
        let new = lookup(&sa, key).map(|i| &sa[i].1);
        match (old, new) {
            (Some(Section::List(b)), Some(Section::List(a))) => {
                for (field, o, n) in list_changes(key, b, a) {
                    out.push(entry(field, o, n, timestamp));
                }
            }
            _ => {
                let text = |s: Option<&Section>| match s {
                    Some(Section::Scalar(v)) => Some(v.clone()),
                    _ => None,
                };
                let (o, mut n) = (text(old), text(new));
                if key == "Geometry" && o == n && o.is_some() && geometry_differs(before, after) {
                    n = n.map(|v| format!("{v}{DIFFERENT_GEOMETRY}"));
                }
                if o != n && (user_set(o.as_ref()) || user_set(n.as_ref())) {
                    out.push(entry(
                        key.clone(),
                        o.unwrap_or_else(|| NONE.to_string()),
                        n.unwrap_or_else(|| NONE.to_string()),
                        timestamp,
                    ));
                }
            }
        }
    }
    // PHY-35: the Parameters and Study matrix sections of Case Setup.
    out.extend(parameter_changes(
        &before.parameters,
        &after.parameters,
        timestamp,
    ));
    out.extend(matrix_changes(
        &(before.parameters.clone(), before.study_matrix.clone()),
        &(after.parameters.clone(), after.study_matrix.clone()),
        timestamp,
    ));
    out
}

/// Entries waiting to be written, with edits of one field made in one interaction (a drag, a
/// value typed key by key) merged into one entry per field: its first old value and its latest
/// new value and time. An edit that ends where it started is dropped.
///
/// Issue #149: the entries are always in time order — a field edited again moves to the end with
/// its new time — so the log never lists a later time before an earlier one when one
/// interaction edits two fields in turn.
#[derive(Default)]
pub struct PendingEdits {
    entries: Vec<ChangeEntry>,
}

impl PendingEdits {
    pub fn push(&mut self, entries: Vec<ChangeEntry>) {
        for entry in entries {
            match self.entries.iter().rposition(|e| e.field == entry.field) {
                Some(at) => {
                    let mut existing = self.entries.remove(at);
                    existing.new_value = entry.new_value;
                    existing.timestamp = entry.timestamp;
                    existing.description = format!(
                        "{}: {} → {}",
                        existing.field.as_deref().unwrap_or_default(),
                        existing.old_value.as_deref().unwrap_or(NONE),
                        existing.new_value.as_deref().unwrap_or(NONE)
                    );
                    if existing.old_value != existing.new_value {
                        self.entries.push(existing);
                    }
                }
                None => self.entries.push(entry),
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn take(&mut self) -> Vec<ChangeEntry> {
        std::mem::take(&mut self.entries)
    }

    /// Put back entries a failed write did not save, ahead of any made since.
    pub fn requeue(&mut self, mut entries: Vec<ChangeEntry>) {
        entries.append(&mut self.entries);
        self.entries = entries;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry::domain::RefinementBox;

    fn edited(f: impl FnOnce(&mut ProjectState)) -> (ProjectState, ProjectState) {
        let before = ProjectState::default();
        let mut after = before.clone();
        f(&mut after);
        (before, after)
    }

    #[test]
    fn test_issue_49_each_changed_field_is_one_entry_with_old_and_new() {
        let (before, after) = edited(|s| {
            s.geometry.domain.upstream_chords = 5.0;
            s.geometry.material_point = [1.0, 2.0, 3.0];
            s.mesh.num_cores = Some(4);
        });
        let entries = changes(&before, &after, "2026-11-22T10:00:00Z");
        let rows: Vec<(String, String, String)> = entries
            .iter()
            .map(|e| {
                (
                    e.field.clone().unwrap(),
                    e.old_value.clone().unwrap(),
                    e.new_value.clone().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("Domain upstream (chords)".into(), "0".into(), "5".into()),
                (
                    "Material point".into(),
                    "(0, 0, 0)".into(),
                    "(1, 2, 3)".into()
                ),
                ("Core count".into(), "—".into(), "4".into()),
            ]
        );
        assert!(entries.iter().all(|e| e.kind == PROJECT_EDIT_KIND
            && e.timestamp == "2026-11-22T10:00:00Z"
            && !e.is_suppressible()));
    }

    #[test]
    fn test_issue_49_added_and_removed_items_read_dash_on_the_missing_side() {
        let (before, after) = edited(|s| {
            s.geometry.patches.name_patch(&[0, 1], "wing");
            s.geometry.refinement_boxes.push(RefinementBox {
                center: [0.5, 0.5, 0.0],
                half_extents: [0.5, 0.5, 0.1],
            });
        });
        let entries = changes(&before, &after, "t");
        let row = |field: &str| {
            let e = entries
                .iter()
                .find(|e| e.field.as_deref() == Some(field))
                .unwrap_or_else(|| panic!("{field} in {entries:?}"));
            (e.old_value.clone().unwrap(), e.new_value.clone().unwrap())
        };
        assert_eq!(row("Patch 'wing'"), ("—".into(), "2 faces".into()));
        assert_eq!(
            row("Refinement box 1"),
            (
                "—".into(),
                "centre (0.5, 0.5, 0), half-extents (0.5, 0.5, 0.1)".into()
            )
        );
        let back = changes(&after, &before, "t");
        assert!(back
            .iter()
            .any(|e| e.field.as_deref() == Some("Patch 'wing'")
                && e.new_value.as_deref() == Some("—")));
    }

    #[test]
    fn test_issue_49_a_derived_default_following_the_geometry_is_not_an_edit() {
        let (before, after) = edited(|s| {
            s.mesh.mesh_settings.base_cell_size = Some(0.5);
            s.mesh.mesh_settings.base_cell_size_derived = true;
        });
        assert!(changes(&before, &after, "t").is_empty());
        let mut set = after.clone();
        set.mesh.mesh_settings.base_cell_size = Some(0.3);
        set.mesh.mesh_settings.base_cell_size_derived = false;
        let entries = changes(&after, &set, "t");
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].old_value.as_deref(),
            Some("0.5 (geometry-derived default)")
        );
        assert_eq!(entries[0].new_value.as_deref(), Some("0.3"));
    }

    #[test]
    fn test_issue_49_case_setup_and_mesh_runs_are_not_repeated_here() {
        let (before, after) = edited(|s| {
            s.case_setup.solved = true;
            s.case_setup.wizard.inlet_velocity_text = "25".into();
            s.mesh.override_recorded = true;
        });
        assert!(changes(&before, &after, "t").is_empty());
    }

    #[test]
    fn test_issue_49_consecutive_edits_of_one_field_merge_and_a_round_trip_drops() {
        let entry = |field: &str, old: &str, new: &str, t: &str| ChangeEntry {
            timestamp: t.into(),
            kind: PROJECT_EDIT_KIND.into(),
            field: Some(field.into()),
            old_value: Some(old.into()),
            new_value: Some(new.into()),
            ..ChangeEntry::default()
        };
        let mut pending = PendingEdits::default();
        pending.push(vec![entry("Domain upstream (chords)", "2", "2.1", "t1")]);
        pending.push(vec![entry("Domain upstream (chords)", "2.1", "3", "t2")]);
        pending.push(vec![entry(
            "Material point",
            "(0, 0, 0)",
            "(1, 0, 0)",
            "t3",
        )]);
        pending.push(vec![entry("Domain upstream (chords)", "3", "4", "t4")]);
        pending.push(vec![entry("Core count", "2", "3", "t5")]);
        pending.push(vec![entry("Core count", "3", "2", "t6")]);
        let taken = pending.take();
        let rows: Vec<_> = taken
            .iter()
            .map(|e| {
                (
                    e.field.clone().unwrap(),
                    e.old_value.clone().unwrap(),
                    e.new_value.clone().unwrap(),
                    e.timestamp.clone(),
                )
            })
            .collect();
        // One entry per field, in time order (issue #149): the material point (t3) was last
        // edited before the domain value (t4), so it is listed first.
        assert_eq!(
            rows,
            vec![
                (
                    "Material point".into(),
                    "(0, 0, 0)".into(),
                    "(1, 0, 0)".into(),
                    "t3".into()
                ),
                (
                    "Domain upstream (chords)".into(),
                    "2".into(),
                    "4".into(),
                    "t4".into()
                ),
            ]
        );
        assert!(pending.is_empty());
    }

    fn rows(entries: &[ChangeEntry]) -> Vec<(String, String, String)> {
        entries
            .iter()
            .map(|e| {
                (
                    e.field.clone().unwrap(),
                    e.old_value.clone().unwrap(),
                    e.new_value.clone().unwrap(),
                )
            })
            .collect()
    }

    fn pending_entry(field: &str, old: &str, new: &str) -> ChangeEntry {
        ChangeEntry {
            timestamp: "t".into(),
            kind: PROJECT_EDIT_KIND.into(),
            field: Some(field.into()),
            old_value: Some(old.into()),
            new_value: Some(new.into()),
            ..ChangeEntry::default()
        }
    }

    /// Issue #149 (#128 review): one interaction edits field A, then B, then A again. The written
    /// order follows time — never a later time before an earlier one — and an edit that ends
    /// where it started leaves no entry behind, whatever else was edited in between.
    #[test]
    fn test_issue_149_pending_edits_stay_in_time_order() {
        let at = |field: &str, old: &str, new: &str, t: &str| ChangeEntry {
            timestamp: t.into(),
            ..pending_entry(field, old, new)
        };
        let mut pending = PendingEdits::default();
        pending.push(vec![at(
            "Domain upstream (chords)",
            "1",
            "2",
            "2026-11-23T10:00:01Z",
        )]);
        pending.push(vec![at(
            "Domain downstream (chords)",
            "5",
            "6",
            "2026-11-23T10:00:02Z",
        )]);
        pending.push(vec![at(
            "Domain upstream (chords)",
            "2",
            "3",
            "2026-11-23T10:00:03Z",
        )]);
        pending.push(vec![at(
            "Material point",
            "(0, 0, 0)",
            "(1, 0, 0)",
            "2026-11-23T10:00:04Z",
        )]);
        pending.push(vec![at(
            "Domain downstream (chords)",
            "6",
            "7",
            "2026-11-23T10:00:05Z",
        )]);
        // A field that returns to where it began disappears, between the others.
        pending.push(vec![at("Core count", "2", "3", "2026-11-23T10:00:06Z")]);
        pending.push(vec![at(
            "Material point",
            "(1, 0, 0)",
            "(0, 0, 0)",
            "2026-11-23T10:00:07Z",
        )]);
        pending.push(vec![at("Core count", "3", "2", "2026-11-23T10:00:08Z")]);
        let taken = pending.take();
        let listed: Vec<(&str, &str, &str, &str)> = taken
            .iter()
            .map(|e| {
                (
                    e.field.as_deref().unwrap(),
                    e.old_value.as_deref().unwrap(),
                    e.new_value.as_deref().unwrap(),
                    e.timestamp.as_str(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            vec![
                ("Domain upstream (chords)", "1", "3", "2026-11-23T10:00:03Z"),
                (
                    "Domain downstream (chords)",
                    "5",
                    "7",
                    "2026-11-23T10:00:05Z"
                ),
            ]
        );
        let times: Vec<&str> = taken.iter().map(|e| e.timestamp.as_str()).collect();
        assert!(times.windows(2).all(|w| w[0] <= w[1]), "{times:?}");
        // The description follows the merged values.
        assert_eq!(taken[0].description, "Domain upstream (chords): 1 → 3");

        // The smallest case: A, then B, then A again, and the interaction ends. Merged in place,
        // A (now at 03) would be listed before B (02).
        let mut short = PendingEdits::default();
        short.push(vec![at(
            "Domain upstream (chords)",
            "1",
            "2",
            "2026-11-23T10:00:01Z",
        )]);
        short.push(vec![at("Core count", "2", "3", "2026-11-23T10:00:02Z")]);
        short.push(vec![at(
            "Domain upstream (chords)",
            "2",
            "5",
            "2026-11-23T10:00:03Z",
        )]);
        let taken = short.take();
        let order: Vec<(&str, &str)> = taken
            .iter()
            .map(|e| (e.field.as_deref().unwrap(), e.timestamp.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![
                ("Core count", "2026-11-23T10:00:02Z"),
                ("Domain upstream (chords)", "2026-11-23T10:00:03Z"),
            ]
        );
    }

    /// Review: two fields changed together (a drag that moves both) merge per field, not only
    /// against the entry made last.
    #[test]
    fn test_issue_49_two_fields_changed_together_still_merge() {
        let mut pending = PendingEdits::default();
        for step in 1..=5 {
            pending.push(vec![
                pending_entry(
                    "Domain upstream (chords)",
                    &step.to_string(),
                    &(step + 1).to_string(),
                ),
                pending_entry(
                    "Domain downstream (chords)",
                    &(10 + step).to_string(),
                    &(11 + step).to_string(),
                ),
            ]);
        }
        let taken = pending.take();
        assert_eq!(taken.len(), 2, "{taken:?}");
        assert_eq!(taken[0].old_value.as_deref(), Some("1"));
        assert_eq!(taken[0].new_value.as_deref(), Some("6"));
        assert_eq!(taken[1].old_value.as_deref(), Some("11"));
        assert_eq!(taken[1].new_value.as_deref(), Some("16"));
    }

    /// Review (Security Baseline): a closed-surface zone is recorded by its file name and its
    /// numbers, never by the path it came from and never as JSON.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_issue_49_zone_values_are_labels_not_paths_or_json() {
        use meshing::refinement_zone::{RefinementZone, ZoneShape};
        let mut after = ProjectState::default();
        after.mesh.mesh_settings.zones = vec![
            RefinementZone {
                shape: ZoneShape::ClosedSurface {
                    source: std::path::PathBuf::from(r"C:\Users\benny\cases\wing.stl"),
                },
                level: 3,
            },
            RefinementZone {
                shape: ZoneShape::Box {
                    min: [0.0, 0.0, 0.0],
                    max: [1.0, 2.0, 3.0],
                },
                level: 2,
            },
            RefinementZone {
                shape: ZoneShape::Sphere {
                    centre: [1.0, 1.0, 1.0],
                    radius: 0.5,
                },
                level: 4,
            },
            RefinementZone {
                shape: ZoneShape::Cylinder {
                    point1: [0.0, 0.0, 0.0],
                    point2: [0.0, 0.0, 2.0],
                    radius: 0.25,
                },
                level: 1,
            },
        ];
        let rows = rows(&changes(&ProjectState::default(), &after, "t"));
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[0],
            (
                "Refinement zone 1".into(),
                "—".into(),
                "Closed surface wing.stl, level 3".into()
            )
        );
        assert_eq!(rows[1].2, "Box, min (0, 0, 0), max (1, 2, 3), level 2");
        assert_eq!(rows[2].2, "Sphere, centre (1, 1, 1), radius 0.5, level 4");
        assert_eq!(
            rows[3].2,
            "Cylinder, from (0, 0, 0) to (0, 0, 2), radius 0.25, level 1"
        );
    }

    /// Review: no value any field of a fully populated state can record holds a path, a user
    /// name, or JSON.
    /// MSH-03: switching a snappyHexMesh stage off is one named change in the history.
    #[test]
    fn test_msh_03_stage_switch_is_a_named_change() {
        let mut after = ProjectState::default();
        after.mesh.mesh_settings.stages.add_layers = false;
        let entries = changes(&ProjectState::default(), &after, "t");
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert!(
            entries[0].description.contains("Add boundary layers"),
            "{entries:?}"
        );
        assert_eq!(entries[0].old_value.as_deref(), Some("on"));
        assert_eq!(entries[0].new_value.as_deref(), Some("off"));
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_issue_49_no_recorded_value_holds_a_path_or_json() {
        use meshing::refinement_zone::{RefinementZone, ZoneShape};
        let mut after = ProjectState::default();
        after.geometry.imported_file_name = Some("wing.stl".into());
        after.geometry.patches.name_patch(&[0, 1], "wing");
        after.geometry.refinement_boxes.push(RefinementBox {
            center: [0.5, 0.5, 0.5],
            half_extents: [1.0, 1.0, 1.0],
        });
        after.mesh.mesh_settings.base_cell_size = Some(0.25);
        after.mesh.mesh_settings.geometry_box_levels = vec![Some(3)];
        after.mesh.num_cores = Some(4);
        after.mesh.mesh_settings.zones = vec![RefinementZone {
            shape: ZoneShape::ClosedSurface {
                source: std::path::PathBuf::from(r"C:\Users\someone\secret folder\body.stl"),
            },
            level: 2,
        }];
        let entries = changes(&ProjectState::default(), &after, "t");
        assert_eq!(entries.len(), 5, "{entries:?}");
        for e in entries {
            for v in [
                e.old_value.as_deref(),
                e.new_value.as_deref(),
                Some(e.description.as_str()),
            ]
            .into_iter()
            .flatten()
            {
                let bad = [":\\", "Users", "someone", "secret", "/", "{", "\""];
                assert!(!bad.iter().any(|b| v.contains(b)), "{v:?} in {e:?}");
            }
        }
    }

    /// Review: a patch renamed to another name keeps its faces and is one entry.
    #[test]
    fn test_issue_49_renaming_a_patch_is_one_entry() {
        let mut before = ProjectState::default();
        before.geometry.patches.name_patch(&[0, 1, 2], "wing");
        let mut after = before.clone();
        after.geometry.patches.patches[0].name = "main_wing".into();
        assert_eq!(
            rows(&changes(&before, &after, "t")),
            vec![("Patch name".into(), "wing".into(), "main_wing".into())]
        );
    }

    /// Review: deleting the first of three refinement boxes records that box as removed, not a
    /// change to every box after it (nor to their levels).
    #[test]
    fn test_issue_49_deleting_box_one_does_not_record_the_later_boxes() {
        let boxes: Vec<RefinementBox> = (0..3)
            .map(|i| RefinementBox {
                center: [i as f32, 0.0, 0.0],
                half_extents: [1.0, 1.0, 1.0],
            })
            .collect();
        let mut before = ProjectState::default();
        before.geometry.refinement_boxes = boxes;
        before.mesh.mesh_settings.geometry_box_levels = vec![Some(2), Some(3), Some(4)];
        let mut after = before.clone();
        after.geometry.refinement_boxes.remove(0);
        after.mesh.mesh_settings.geometry_box_levels = vec![Some(3), Some(4)];
        assert_eq!(
            rows(&changes(&before, &after, "t")),
            vec![(
                "Refinement box 1".into(),
                "centre (0, 0, 0), half-extents (1, 1, 1)".into(),
                "—".into()
            )]
        );
        // Moving one box in place is one entry for that box.
        let mut moved = before.clone();
        moved.geometry.refinement_boxes[1].center = [9.0, 0.0, 0.0];
        assert_eq!(changes(&before, &moved, "t").len(), 1);
    }

    /// Review: re-importing a file of the same name and size whose surface is different still
    /// records an entry.
    #[test]
    fn test_issue_49_a_same_name_reimport_with_other_geometry_is_recorded() {
        use geometry::mesh::TriangleMesh;
        use std::sync::Arc;
        let state = |x: f32| {
            let mut s = ProjectState::default();
            // The fourth vertex moves inside the box, so the size stays the same.
            s.geometry.imported_mesh = Some(Arc::new(TriangleMesh {
                vertices: vec![
                    [0.0, 0.0, 0.0],
                    [2.0, 0.0, 0.0],
                    [0.0, 2.0, 0.0],
                    [x, 0.5, 0.0],
                ],
                triangles: vec![[0, 1, 2]],
            }));
            s.geometry.imported_file_name = Some("wing.stl".into());
            s.geometry.watertight_loop_count = 1;
            s
        };
        let entries = changes(&state(0.5), &state(1.5), "t");
        assert_eq!(entries.len(), 1);
        assert!(entries[0]
            .new_value
            .as_deref()
            .unwrap()
            .ends_with("(different geometry)"));
        // The same surface (a fresh copy of equal data) is not an edit.
        assert!(changes(&state(1.0), &state(1.0), "t").is_empty());
    }

    /// INT-07: a CAD file that changed one dimension, with the same triangle count, shows its
    /// new size in the entry.
    #[test]
    fn test_int_07_a_changed_dimension_shows_in_the_geometry_entry() {
        use geometry::mesh::TriangleMesh;
        use std::sync::Arc;
        let state = |length: f32| {
            let mut s = ProjectState::default();
            s.geometry.imported_mesh = Some(Arc::new(TriangleMesh {
                vertices: vec![[0.0, 0.0, 0.0], [length, 0.0, 0.0], [0.0, 1.0, 0.0]],
                triangles: vec![[0, 1, 2]],
            }));
            s.geometry.imported_file_name = Some("wing.step".into());
            s
        };
        let entries = changes(&state(100.0), &state(110.0), "t");
        assert_eq!(entries.len(), 1);
        assert!(entries[0]
            .old_value
            .as_deref()
            .unwrap()
            .contains("extent 100 x 1 x 0"));
        assert!(entries[0]
            .new_value
            .as_deref()
            .unwrap()
            .contains("extent 110 x 1 x 0"));
    }
}
