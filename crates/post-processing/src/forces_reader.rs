//! Reads the per-patch `forces` function object output `case-writer` configures (one per wall
//! patch — see `case_writer::forces_function_object`) and assembles the Force Breakdown table
//! (TOR-05-vVxfHwY): pressure and viscous force and moment totals for each named patch and for
//! the whole model.
//!
//! **File format (Key Decision):** two on-disk layouts are supported, since the OpenFOAM
//! version this MVP drives (`CLAUDE.md`: v2406 and OpenFOAM 11) write different ones for the
//! same `forces` function object:
//! - **OpenFOAM 11:** one combined `postProcessing/<name>/<time>/forces.dat`, nested-parens:
//!   `<time> ((px py pz) (vx vy vz) (porx pory porz)) ((mpx mpy mpz) (mvx mvy mvz) (…))`.
//! - **OpenFOAM v2406 (ESI):** separate `force.dat` and `moment.dat`, each flat columns:
//!   `<time> <total xyz> <pressure xyz> <viscous xyz> <porous xyz>`.
//!
//! Both are read but porous is not surfaced (no porous-zone support in this MVP). Matching
//! either against a real solver run of the matching version is the nightly/weekly validation
//! gate's job (`docs/implementation-plan.md` §7.1); both are exercised here against
//! hand-written fixtures in their respective layouts, mirroring `field_reader`'s convention.
//! If neither layout is found, `read_patch_forces` reports `PostProcessingError::Incomplete`;
//! `read_all_patch_forces` turns that into a named message identifying which patch and layout
//! was expected, for the Force Breakdown table to show instead of silently disappearing.

use crate::PostProcessingError;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceMomentComponents {
    pub pressure: [f64; 3],
    pub viscous: [f64; 3],
}

impl ForceMomentComponents {
    pub fn total(&self) -> [f64; 3] {
        [
            self.pressure[0] + self.viscous[0],
            self.pressure[1] + self.viscous[1],
            self.pressure[2] + self.viscous[2],
        ]
    }

    fn add(&self, other: &ForceMomentComponents) -> ForceMomentComponents {
        ForceMomentComponents {
            pressure: [
                self.pressure[0] + other.pressure[0],
                self.pressure[1] + other.pressure[1],
                self.pressure[2] + other.pressure[2],
            ],
            viscous: [
                self.viscous[0] + other.viscous[0],
                self.viscous[1] + other.viscous[1],
                self.viscous[2] + other.viscous[2],
            ],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchForces {
    pub patch: String,
    pub force: ForceMomentComponents,
    pub moment: ForceMomentComponents,
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// PST-08: `m + r x f`, the moment `m` (about some point) moved to a point `r` back from it.
fn shifted(m: [f64; 3], r: [f64; 3], f: [f64; 3]) -> [f64; 3] {
    let c = cross(r, f);
    [m[0] + c[0], m[1] + c[1], m[2] + c[2]]
}

impl PatchForces {
    /// PST-08: the same forces with the moments about `to` instead of `from`. Exact: a moment
    /// about `c` is the sum of `(x - c) x f` over the faces, so moving the centre adds
    /// `(from - to) x F`, for the pressure and viscous parts each.
    pub fn about(&self, from: [f64; 3], to: [f64; 3]) -> PatchForces {
        let r = [from[0] - to[0], from[1] - to[1], from[2] - to[2]];
        PatchForces {
            patch: self.patch.clone(),
            force: self.force,
            moment: ForceMomentComponents {
                pressure: shifted(self.moment.pressure, r, self.force.pressure),
                viscous: shifted(self.moment.viscous, r, self.force.viscous),
            },
        }
    }
}

/// OpenFOAM 11's layout: `<time> ((px py pz) (vx vy vz)) ((mpx mpy mpz) (mvx mvy mvz))` — the
/// form a real OpenFOAM 11 run with no porous zones writes (header `# Time forces(pressure
/// viscous) moments(pressure viscous)`, seen on the WSL2 backend while validating Epic
/// KkBQccl) — or, with porous zones, a third `(x y z)` group in each.
fn parse_nested_forces_line(line: &str) -> Option<(ForceMomentComponents, ForceMomentComponents)> {
    let floats: Vec<f64> = line
        .split(['(', ')'])
        .flat_map(|s| s.split_whitespace())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    // time + force groups (pressure, viscous[, porous]) + the same moment groups.
    let group = match floats.len() {
        13 => 6,
        19 => 9,
        _ => return None,
    };
    let force = ForceMomentComponents {
        pressure: [floats[1], floats[2], floats[3]],
        viscous: [floats[4], floats[5], floats[6]],
    };
    let m = 1 + group;
    let moment = ForceMomentComponents {
        pressure: [floats[m], floats[m + 1], floats[m + 2]],
        viscous: [floats[m + 3], floats[m + 4], floats[m + 5]],
    };
    Some((force, moment))
}

/// ESI OpenFOAM v2406's layout (one component group, `force.dat` or `moment.dat`): flat
/// `<time> <total xyz> <pressure xyz> <viscous xyz>`, plus `<porous xyz>` only when the case
/// has porous zones. A real v2406 run with no porosity writes the 10-column form (header
/// `# Time total_x total_y total_z pressure_x … viscous_z`, seen on the WSL2 backend while
/// validating Epic KkBQccl); the 13-column form is accepted too.
fn parse_flat_components_line(line: &str) -> Option<ForceMomentComponents> {
    let floats: Vec<f64> = line
        .split_whitespace()
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    // time + total(3) + pressure(3) + viscous(3) [+ porous(3)].
    if floats.len() != 10 && floats.len() != 13 {
        return None;
    }
    Some(ForceMomentComponents {
        pressure: [floats[4], floats[5], floats[6]],
        viscous: [floats[7], floats[8], floats[9]],
    })
}

/// The complete data lines of a function-object file, in file order: only lines the solver has
/// finished writing (terminated by `\n`), never a comment. A final line with no newline may
/// still be mid-write — a cut-off number (`2.78627` of `2.786276160002e-09`) or a cut-off
/// porous group would otherwise parse as a plausible, wrong value — so it is never read (the
/// same rule as `run_control::force_coeffs::ForceCoeffsTail`).
fn complete_data_lines(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.split_inclusive('\n')
        .filter(|l| l.ends_with('\n'))
        .map(|l| l.trim_end_matches(['\n', '\r']))
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
}

/// A data line's leading time value.
fn line_time(line: &str) -> Option<f64> {
    line.split_whitespace().next()?.parse().ok()
}

fn read_nested_forces(path: &Path) -> Option<(ForceMomentComponents, ForceMomentComponents)> {
    let text = std::fs::read_to_string(path).ok()?;
    let line = complete_data_lines(&text).next_back()?;
    parse_nested_forces_line(line)
}

/// v2406 writes force and moment to two files; their rows are paired by time — the latest time
/// both files have completely written — never by each file's own last line.
fn read_flat_forces(
    force_path: &Path,
    moment_path: &Path,
) -> Option<(ForceMomentComponents, ForceMomentComponents)> {
    let force_text = std::fs::read_to_string(force_path).ok()?;
    let moment_text = std::fs::read_to_string(moment_path).ok()?;
    let moments: Vec<(f64, &str)> = complete_data_lines(&moment_text)
        .filter_map(|l| Some((line_time(l)?, l)))
        .collect();
    let paired = complete_data_lines(&force_text)
        .rev()
        .find_map(|force_line| {
            let time = line_time(force_line)?;
            let (_, moment_line) = moments.iter().rev().find(|(t, _)| *t == time)?;
            Some((
                parse_flat_components_line(force_line)?,
                parse_flat_components_line(moment_line)?,
            ))
        });
    paired
}

/// The part of a function-object file name after `base` when it is `<base>.dat` or
/// `<base>_<suffix>.dat` (OpenFOAM adds `_0`, `_1`, … when a re-run finds the file already
/// there), e.g. `Some("_1")` for `force_1.dat`; `None` for any other name.
fn output_suffix<'a>(name: &'a str, base: &str) -> Option<&'a str> {
    let rest = name.strip_suffix(".dat")?.strip_prefix(base)?;
    (rest.is_empty() || rest.starts_with('_')).then_some(rest)
}

/// One run's forces output: OpenFOAM 11's combined file, or v2406's force file and the moment
/// file with the same suffix beside it.
enum ForcesOutput {
    Nested(PathBuf),
    Flat { force: PathBuf, moment: PathBuf },
}

/// The newest forces output for one patch, by the same rule as
/// `run_control::force_coeffs::find_force_coeffs_file`: every time directory under `post_dir`
/// is searched (a resume writes under `<startTime>/`, a re-run from 0 writes back under `0/`),
/// suffixed names count (`forces_0.dat` beside the earlier run's `forces.dat`), and the most
/// recently modified file wins, ties going to the later path. Reading only `forces.dat` in the
/// highest time directory showed the earlier run's numbers after a re-run.
fn newest_forces_output(post_dir: &Path) -> Option<ForcesOutput> {
    let mut best: Option<(Option<std::time::SystemTime>, PathBuf, ForcesOutput)> = None;
    for time_dir in std::fs::read_dir(post_dir).ok()?.flatten() {
        let time_path = time_dir.path();
        let is_time_dir = time_path.is_dir()
            && time_dir
                .file_name()
                .to_str()
                .is_some_and(|n| n.parse::<f64>().is_ok());
        if !is_time_dir {
            continue;
        }
        let Ok(files) = std::fs::read_dir(&time_path) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let path = file.path();
            let output = if output_suffix(name, "forces").is_some() {
                ForcesOutput::Nested(path.clone())
            } else if let Some(suffix) = output_suffix(name, "force") {
                ForcesOutput::Flat {
                    force: path.clone(),
                    moment: time_path.join(format!("moment{suffix}.dat")),
                }
            } else {
                continue;
            };
            let modified = file.metadata().ok().and_then(|m| m.modified().ok());
            let newer = best.as_ref().is_none_or(|(best_modified, best_path, _)| {
                modified
                    .cmp(best_modified)
                    .then_with(|| path.cmp(best_path))
                    .is_gt()
            });
            if newer {
                best = Some((modified, path, output));
            }
        }
    }
    best.map(|(_, _, output)| output)
}

/// ORN-C-008: the file(s) `read_patch_forces` reads for `patch` — OpenFOAM 11's `forces.dat`, or
/// ESI v2406's `force.dat` and `moment.dat` — so an export can hash exactly what it used.
/// Empty when the patch has no forces output.
pub fn patch_forces_source_files(case_dir: &Path, patch: &str) -> Vec<PathBuf> {
    let post_dir = case_dir
        .join("postProcessing")
        .join(format!("{patch}_forces"));
    match newest_forces_output(&post_dir) {
        Some(ForcesOutput::Nested(path)) => vec![path],
        Some(ForcesOutput::Flat { force, moment }) => vec![force, moment],
        None => Vec::new(),
    }
}

/// Reads one patch's latest forces/moments from the newest output under
/// `<case_dir>/postProcessing/<patch>_forces/<time>/`: OpenFOAM 11's combined `forces.dat` or
/// ESI v2406's separate `force.dat`/`moment.dat` (either possibly suffixed `_<n>`).
pub fn read_patch_forces(case_dir: &Path, patch: &str) -> Result<PatchForces, PostProcessingError> {
    let post_dir = case_dir
        .join("postProcessing")
        .join(format!("{patch}_forces"));
    let (force, moment) = match newest_forces_output(&post_dir) {
        Some(ForcesOutput::Nested(path)) => read_nested_forces(&path),
        Some(ForcesOutput::Flat { force, moment }) => read_flat_forces(&force, &moment),
        None => None,
    }
    .ok_or(PostProcessingError::Incomplete)?;
    Ok(PatchForces {
        patch: patch.to_string(),
        force,
        moment,
    })
}

fn total_row(rows: &[PatchForces]) -> PatchForces {
    let mut total = PatchForces {
        patch: "Total".to_string(),
        force: ForceMomentComponents::default(),
        moment: ForceMomentComponents::default(),
    };
    for row in rows {
        total.force = total.force.add(&row.force);
        total.moment = total.moment.add(&row.moment);
    }
    total
}

/// TOR-05-vVxfHwY: every named wall patch's row, plus a "Total" row summing them all. Reports a
/// named message (not a silent gap) naming the patch and the layouts it looked for, when
/// neither forces-output layout exists for a patch.
pub fn read_all_patch_forces(
    case_dir: &Path,
    wall_patches: &[String],
) -> Result<Vec<PatchForces>, String> {
    let mut rows = Vec::new();
    for patch in wall_patches {
        let forces = read_patch_forces(case_dir, patch).map_err(|_| {
            format!(
                "No forces output found for patch '{patch}': expected \
                 postProcessing/{patch}_forces/<time>/forces.dat (OpenFOAM 11) or \
                 force.dat + moment.dat (OpenFOAM v2406). {REWRITE_AND_RERUN}"
            )
        })?;
        rows.push(forces);
    }
    let total = total_row(&rows);
    rows.push(total);
    Ok(rows)
}

/// The next action for any missing or inconsistent forces set-up.
pub const REWRITE_AND_RERUN: &str = "Re-write the case in Case Setup (click Solve on its Review \
     step), re-run it on Run & Monitor, then click Reload Results.";

/// The body between the braces of the top-level-or-nested dictionary entry named `name`
/// (e.g. `wing_forces { … }` inside `functions { … }`), comments already stripped.
fn dict_block<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let bytes = text.as_bytes();
    let mut search_from = 0;
    while let Some(found) = text[search_from..].find(name) {
        let start = search_from + found;
        let end = start + name.len();
        search_from = end;
        let before_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if !(before_ok && after_ok) {
            continue;
        }
        let rest = &text[end..];
        let open = rest.len() - rest.trim_start().len();
        if !rest[open..].starts_with('{') {
            continue;
        }
        let body_start = end + open + 1;
        let mut depth = 1usize;
        for (i, c) in text[body_start..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&text[body_start..body_start + i]);
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    None
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b':'
}

/// The value text of `key <value>;` directly inside `body` (one level, not nested blocks).
fn entry_value<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    // Only statements at depth 0 count, so a same-named key inside a sub-dictionary is not
    // taken for this block's own entry.
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    start = i + 1;
                }
            }
            ';' if depth == 0 => {
                let statement = body[start..i].trim();
                start = i + 1;
                if let Some(rest) = statement.strip_prefix(key) {
                    if rest.starts_with(char::is_whitespace) || rest.starts_with('(') {
                        return Some(rest.trim());
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_vector(text: &str) -> Option<[f64; 3]> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let v: Vec<f64> = inner
        .split_whitespace()
        .map(|s| s.parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

/// What the `<patch>_forces` function object in `system/controlDict` was configured with — the
/// moment centre and density the forces output was computed with, read from disk so the table
/// states them rather than assuming them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForcesSettings {
    /// `CofR`, m.
    pub moment_centre: [f64; 3],
    /// `rhoInf`, kg/m³, when `rho rhoInf;` — the density kinematic pressure is scaled by.
    pub rho_inf: Option<f64>,
    /// TOR-05-OmeMQqU: the block carries `DENSITY_MARKER` — `rhoInf` is the density the user
    /// entered in Case Setup (so even exactly 1 means kg/m³, forces in N).
    pub density_from_case_setup: bool,
}

/// TOR-05-OmeMQqU: the comment line `case_writer::forces_function_object::DENSITY_MARKER` writes
/// into every force function object (the two crates do not depend on each other; the app's
/// tests pin the two strings equal). Its presence means `rhoInf` is the freestream density the
/// user entered; a case written before Epic KkBQccl lacks it, and its `rhoInf 1` meant
/// per-unit-density values.
pub const DENSITY_MARKER: &str =
    "// ORION: rhoInf is the freestream density entered in Case Setup (kg/m^3)";

/// `DENSITY_MARKER` as cases written before the rename to ORION (StokesFOAM) carry it: means
/// the same, so such a case's forces are still read in N and N·m.
pub const LEGACY_DENSITY_MARKER: &str =
    "// StokesFOAM: rhoInf is the freestream density entered in Case Setup (kg/m^3)";

/// TOR-05-iCIHWPF: the drag direction, lift direction, and pitch axis the case's `forceCoeffs1`
/// function object was written with (unit vectors; pitch = lift × drag).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceAxes {
    pub drag: [f64; 3],
    pub lift: [f64; 3],
    pub pitch: [f64; 3],
}

/// TOR-05-iCIHWPF: a row's force along the drag and lift directions and its moment about the
/// pitch axis — dot products of the row's total force and moment vectors with the case's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisComponents {
    pub drag: f64,
    pub lift: f64,
    pub pitching_moment: f64,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl ForceAxes {
    /// TOR-05-iCIHWPF: `row`'s Drag = F·d̂, Lift = F·l̂, and Pitching moment = M·p̂, where F and
    /// M are the row's total (pressure + viscous) force and moment about the moment centre.
    pub fn components(&self, row: &PatchForces) -> AxisComponents {
        let f = row.force.total();
        let m = row.moment.total();
        AxisComponents {
            drag: dot(f, self.drag),
            lift: dot(f, self.lift),
            pitching_moment: dot(m, self.pitch),
        }
    }
}

impl ForceAxes {
    /// PST-08: axes from a drag and a lift direction the user chose: both normalised, and the
    /// pitch axis lift x drag (the convention `forceCoeffs1` is written with). The error names
    /// the problem and the fix.
    pub fn from_drag_lift(drag: [f64; 3], lift: [f64; 3]) -> Result<Self, String> {
        let norm = |v: [f64; 3], name: &str| {
            let m = dot(v, v).sqrt();
            if m > 0.0 && m.is_finite() {
                Ok([v[0] / m, v[1] / m, v[2] / m])
            } else {
                Err(format!(
                    "The {name} direction is zero. Enter a direction with a non-zero component."
                ))
            }
        };
        let drag = norm(drag, "drag")?;
        let lift = norm(lift, "lift")?;
        let pitch = cross(lift, drag);
        let m = dot(pitch, pitch).sqrt();
        if m < 1e-9 {
            return Err(
                "The drag and lift directions are parallel. Enter a lift direction at right \
                 angles to the drag direction."
                    .into(),
            );
        }
        Ok(ForceAxes {
            drag,
            lift,
            pitch: [pitch[0] / m, pitch[1] / m, pitch[2] / m],
        })
    }
}

impl ForceBreakdown {
    /// MIL-09: the breakdown with every row's forces and moments written in `system` for the
    /// angle of attack and sideslip (degrees).
    pub fn in_axis_system(
        &self,
        system: crate::axis_systems::AxisSystem,
        alpha_deg: f64,
        beta_deg: f64,
    ) -> ForceBreakdown {
        ForceBreakdown {
            rows: self
                .rows
                .iter()
                .map(|r| r.in_axis_system(system, alpha_deg, beta_deg))
                .collect(),
            ..self.clone()
        }
    }

    /// PST-08: the breakdown with every row's moments about `centre` and, when given, `axes`
    /// for the axis table (the case's own otherwise).
    pub fn in_frame(&self, centre: [f64; 3], axes: Option<ForceAxes>) -> ForceBreakdown {
        ForceBreakdown {
            rows: self
                .rows
                .iter()
                .map(|r| r.about(self.moment_centre, centre))
                .collect(),
            moment_centre: centre,
            units: self.units,
            axes: axes.or(self.axes),
            references: self.references,
        }
    }
}

/// The name of the force-coefficient function object `case-writer` writes.
pub const FORCE_COEFFS_ENTRY: &str = "forceCoeffs1";

/// TOR-05-iCIHWPF: the axes from `forceCoeffs1` in `system/controlDict`, or `None` when the case
/// has none (e.g. written before Epic KkBQccl) — never assumed.
pub fn read_force_axes(case_dir: &Path) -> Option<ForceAxes> {
    let text = read_control_dict(case_dir).ok()?;
    let text = crate::poly_mesh::strip_comments(&text);
    let body = dict_block(&text, FORCE_COEFFS_ENTRY)?;
    let get = |key| entry_value(body, key).and_then(parse_vector);
    Some(ForceAxes {
        drag: get("dragDir")?,
        lift: get("liftDir")?,
        pitch: get("pitchAxis")?,
    })
}

/// PST-01: `system/controlDict` with each `#include "file"` replaced by that file's text
/// (relative to `system/`, two levels deep), as OpenFOAM reads it: a case set up outside
/// ORION, such as the motorBike tutorial, keeps its function objects in included files.
/// `#includeFunc` (a packaged function object) is left as it is.
pub fn read_control_dict(case_dir: &Path) -> std::io::Result<String> {
    let system = case_dir.join("system");
    fn expand(text: &str, dir: &Path, depth: usize) -> String {
        text.lines()
            .map(|line| {
                let t = line.trim();
                let name = t
                    .strip_prefix("#include")
                    .filter(|r| r.starts_with(char::is_whitespace))
                    .map(|r| r.trim().trim_end_matches(';').trim().trim_matches('"'));
                match name {
                    Some(name) if depth > 0 && !name.is_empty() => {
                        match std::fs::read_to_string(dir.join(name)) {
                            Ok(included) => expand(&included, dir, depth - 1),
                            Err(_) => line.to_string(),
                        }
                    }
                    _ => line.to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    let text = std::fs::read_to_string(system.join("controlDict"))?;
    Ok(expand(&text, &system, 2))
}

/// TOR-05-38fDxPS: whether the case was solved with force and moment monitoring off — its
/// `system/controlDict` has no `<patch>_forces` function object for any wall patch and no
/// `forceCoeffs1`. `false` when the file cannot be read (that is reported elsewhere).
pub fn monitoring_was_off(case_dir: &Path, wall_patches: &[String]) -> bool {
    let Ok(text) = read_control_dict(case_dir) else {
        return false;
    };
    let text = crate::poly_mesh::strip_comments(&text);
    dict_block(&text, FORCE_COEFFS_ENTRY).is_none()
        && wall_patches
            .iter()
            .all(|p| dict_block(&text, &format!("{p}_forces")).is_none())
}

/// Reads every wall patch's `<patch>_forces` block from `system/controlDict`; they must all
/// carry the same `CofR` (the project moment centre) and `rhoInf`.
pub fn read_forces_settings(
    case_dir: &Path,
    wall_patches: &[String],
) -> Result<ForcesSettings, String> {
    let raw = read_control_dict(case_dir)
        .map_err(|_| format!("system/controlDict could not be read. {REWRITE_AND_RERUN}"))?;
    let text = crate::poly_mesh::strip_comments(&raw);
    let mut settings: Option<(String, ForcesSettings)> = None;
    for patch in wall_patches {
        let name = format!("{patch}_forces");
        let density_from_case_setup = dict_block(&raw, &name).is_some_and(|body| {
            body.contains(DENSITY_MARKER) || body.contains(LEGACY_DENSITY_MARKER)
        });
        let body = dict_block(&text, &name).ok_or_else(|| {
            format!(
                "system/controlDict has no {name} function object, so the centre the moments \
                 were taken about is unknown. {REWRITE_AND_RERUN}"
            )
        })?;
        let moment_centre = entry_value(body, "CofR")
            .and_then(parse_vector)
            .ok_or_else(|| {
                format!(
                    "The {name} function object in system/controlDict has no readable \
                     `CofR (x y z);` moment centre. {REWRITE_AND_RERUN}"
                )
            })?;
        let rho_inf = match entry_value(body, "rho") {
            Some("rhoInf") => Some(
                entry_value(body, "rhoInf")
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| *v > 0.0 && v.is_finite())
                    .ok_or_else(|| {
                        format!(
                            "The {name} function object in system/controlDict sets `rho \
                             rhoInf;` but has no positive `rhoInf` value. {REWRITE_AND_RERUN}"
                        )
                    })?,
            ),
            _ => None,
        };
        let this = ForcesSettings {
            moment_centre,
            rho_inf,
            density_from_case_setup,
        };
        match &settings {
            None => settings = Some((name, this)),
            Some((first, s)) if *s != this => {
                return Err(format!(
                    "The {first} and {name} function objects in system/controlDict use \
                     different moment centres or densities, so their rows cannot be summed \
                     into one Total. {REWRITE_AND_RERUN}"
                ));
            }
            Some(_) => {}
        }
    }
    settings.map(|(_, s)| s).ok_or_else(|| {
        "The case has no wall patches, so there are no forces to break down.".to_string()
    })
}

/// The physical units the forces output is in — decided from the case's own pressure units and
/// the forces function object's density setting, never assumed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ForceUnits {
    /// Kinematic pressure (incompressible) with `rhoInf = 1`: the output is per unit density.
    PerUnitDensity,
    /// Kinematic pressure scaled by `rhoInf` (kg/m³) into newtons.
    ScaledByRhoInf(f64),
    /// Static pressure in pascals (compressible): newtons.
    Newtons,
}

impl ForceUnits {
    pub fn force_unit(&self) -> &'static str {
        match self {
            ForceUnits::PerUnitDensity => "m⁴/s²",
            _ => "N",
        }
    }

    pub fn moment_unit(&self) -> &'static str {
        match self {
            ForceUnits::PerUnitDensity => "m⁵/s²",
            _ => "N·m",
        }
    }

    /// The table's units note.
    pub fn note(&self) -> String {
        match self {
            ForceUnits::PerUnitDensity => "Kinematic values (per unit density): the forces \
                 function object uses rhoInf = 1 with the case's kinematic pressure, so force \
                 is in m⁴/s² and moment in m⁵/s². Multiply by the fluid density in kg/m³ for N \
                 and N·m."
                .to_string(),
            ForceUnits::ScaledByRhoInf(rho) => format!(
                "Force in N and moment in N·m: the case's kinematic pressure is scaled by \
                 rhoInf = {rho} kg/m³ in the forces function object."
            ),
            ForceUnits::Newtons => {
                "Force in N and moment in N·m (the case's pressure is in Pa).".to_string()
            }
        }
    }
}

/// TOR-05-vVxfHwY: the whole Force Breakdown — rows, the moment centre they are about, their
/// units, and (TOR-05-iCIHWPF) the case's drag/lift/pitch axes when it has them.
#[derive(Clone, Debug, PartialEq)]
pub struct ForceBreakdown {
    /// Every wall patch (name order), then "Total".
    pub rows: Vec<PatchForces>,
    pub moment_centre: [f64; 3],
    pub units: ForceUnits,
    pub axes: Option<ForceAxes>,
    /// MIL-09: the reference area and length the coefficients use, when the case has them.
    pub references: Option<ForceReferences>,
}

/// MIL-09: `Aref` and `lRef` of the case's `forceCoeffs1`, SI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceReferences {
    pub area_m2: f64,
    pub length_m: f64,
}

/// MIL-09: the reference area and length from `forceCoeffs1` in `system/controlDict`, or `None`
/// when it has none (never assumed).
pub fn read_force_references(case_dir: &Path) -> Option<ForceReferences> {
    let text = read_control_dict(case_dir).ok()?;
    let text = crate::poly_mesh::strip_comments(&text);
    let body = dict_block(&text, FORCE_COEFFS_ENTRY)?;
    let get = |key| entry_value(body, key).and_then(|v| v.trim().parse::<f64>().ok());
    Some(ForceReferences {
        area_m2: get("Aref")?,
        length_m: get("lRef")?,
    })
}

/// TOR-05-vVxfHwY: the Force Breakdown's states once a case has loaded.
#[derive(Clone, Debug, PartialEq)]
pub enum ForceBreakdownState {
    /// The case declares no `type wall;` patch.
    NoWallPatches,
    /// TOR-05-38fDxPS: the run was solved with force and moment monitoring off — no force
    /// function object was written, so there is nothing to break down.
    MonitoringOff,
    /// The forces output or its settings are missing/inconsistent: the problem and next action.
    Unavailable(String),
    Ready(ForceBreakdown),
}

/// TOR-05-vVxfHwY: reads the Force Breakdown once (on the case loader's thread). `p_unit` is
/// the unit label of the case's `p` field (`field_reader::unit_label`).
pub fn read_force_breakdown(
    case_dir: &Path,
    wall_patches: &[String],
    p_unit: &str,
) -> ForceBreakdownState {
    if wall_patches.is_empty() {
        return ForceBreakdownState::NoWallPatches;
    }
    // TOR-05-38fDxPS: monitoring off is a state of its own, not a missing-output error.
    if monitoring_was_off(case_dir, wall_patches) {
        return ForceBreakdownState::MonitoringOff;
    }
    let result = (|| {
        // The output itself first: its absence is the more fundamental problem to name.
        let rows = read_all_patch_forces(case_dir, wall_patches)?;
        let settings = read_forces_settings(case_dir, wall_patches)?;
        let units = if p_unit == crate::derived_fields::KINEMATIC_PRESSURE_UNIT {
            match settings.rho_inf {
                // TOR-05-OmeMQqU: the user's density, whatever its value — 1 included — scales
                // the kinematic pressure into newtons.
                Some(rho) if settings.density_from_case_setup => ForceUnits::ScaledByRhoInf(rho),
                // A case written before Epic KkBQccl: `rhoInf 1` meant per unit density.
                Some(1.0) => ForceUnits::PerUnitDensity,
                Some(rho) => ForceUnits::ScaledByRhoInf(rho),
                None => {
                    return Err(format!(
                        "The case's pressure is kinematic ({p_unit}) but its forces function \
                         objects do not set `rho rhoInf;` with a density, so the force units \
                         are unknown. {REWRITE_AND_RERUN}"
                    ))
                }
            }
        } else if p_unit == "Pa" {
            ForceUnits::Newtons
        } else {
            return Err(format!(
                "The case's pressure field p is in {p_unit}, so the units of its forces output \
                 are unknown. Give 0/p and the final time's p a `dimensions` entry, then click \
                 Reload Results."
            ));
        };
        Ok(ForceBreakdown {
            rows,
            moment_centre: settings.moment_centre,
            units,
            axes: read_force_axes(case_dir),
            references: read_force_references(case_dir),
        })
    })();
    match result {
        Ok(breakdown) => ForceBreakdownState::Ready(breakdown),
        Err(message) => ForceBreakdownState::Unavailable(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// PST-08: two point forces; moments about any centre equal the direct sum of (x - c) x f.
    #[test]
    fn test_pst_08_moments_about_a_new_centre_equal_the_direct_sum() {
        let forces = [
            ([1.0, 2.0, 0.5], [3.0, -1.0, 2.0]),
            ([-2.0, 0.0, 1.0], [0.5, 4.0, -1.0]),
        ];
        let moment_about = |c: [f64; 3]| {
            forces.iter().fold([0.0; 3], |m, (x, f)| {
                let r = [x[0] - c[0], x[1] - c[1], x[2] - c[2]];
                let t = cross(r, *f);
                [m[0] + t[0], m[1] + t[1], m[2] + t[2]]
            })
        };
        let total_f = [3.5, 3.0, 1.0];
        let from = [0.25, 0.0, 0.0];
        let row = PatchForces {
            patch: "wing".into(),
            force: ForceMomentComponents {
                pressure: total_f,
                viscous: [0.0; 3],
            },
            moment: ForceMomentComponents {
                pressure: moment_about(from),
                viscous: [0.0; 3],
            },
        };
        for to in [[0.0; 3], [1.0, -2.0, 3.0], [0.25, 0.0, 0.0]] {
            let moved = row.about(from, to);
            let expected = moment_about(to);
            for (got, want) in moved.moment.pressure.iter().zip(expected) {
                assert!((got - want).abs() < 1e-12, "{to:?}");
            }
            assert_eq!(moved.force, row.force);
        }
    }

    /// PST-01: function objects kept in an `#include`d file (the motorBike tutorial's layout)
    /// are read; a missing include is left as it is.
    #[test]
    fn test_pst_01_control_dict_includes_are_expanded() {
        let case_dir = unique_dir("include");
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(
            case_dir.join("system/controlDict"),
            "application simpleFoam;\nfunctions\n{\n    #include \"forceCoeffs\"\n    #include \"missing\"\n    #includeFunc yPlus\n}\n",
        )
        .unwrap();
        std::fs::write(
            case_dir.join("system/forceCoeffs"),
            "forceCoeffs1\n{\n    type forceCoeffs;\n    liftDir (0 0 1);\n    dragDir (1 0 0);\n    pitchAxis (0 1 0);\n}\n",
        )
        .unwrap();
        let text = read_control_dict(&case_dir).unwrap();
        assert!(text.contains("forceCoeffs1\n{"), "{text}");
        assert!(text.contains("#include \"missing\""), "{text}");
        assert!(text.contains("#includeFunc yPlus"), "{text}");
        let axes = read_force_axes(&case_dir).expect("axes from the included file");
        assert_eq!(axes.lift, [0.0, 0.0, 1.0]);
        assert!(!monitoring_was_off(&case_dir, &["wall".to_string()]));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_pst_08_axes_from_drag_and_lift() {
        let a = ForceAxes::from_drag_lift([2.0, 0.0, 0.0], [0.0, 3.0, 0.0]).unwrap();
        assert_eq!(a.drag, [1.0, 0.0, 0.0]);
        assert_eq!(a.lift, [0.0, 1.0, 0.0]);
        assert_eq!(a.pitch, [0.0, 0.0, -1.0]);
        let e = ForceAxes::from_drag_lift([0.0; 3], [0.0, 1.0, 0.0]).unwrap_err();
        assert!(e.starts_with("The drag direction is zero."), "{e}");
        let e = ForceAxes::from_drag_lift([1.0, 0.0, 0.0], [-2.0, 0.0, 0.0]).unwrap_err();
        assert!(
            e.starts_with("The drag and lift directions are parallel."),
            "{e}"
        );
    }

    fn unique_dir(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-forces-reader-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    fn write_forces_file(case_dir: &Path, patch: &str, line: &str) {
        let dir = case_dir
            .join("postProcessing")
            .join(format!("{patch}_forces"))
            .join("1000");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("forces.dat"),
            format!("# Forces\n# Time forces(pressure,viscous,porous) moment(pressure,viscous,porous)\n{line}\n"),
        )
        .unwrap();
    }

    /// TOR-05-vVxfHwY: a hand-written fixture in OpenFOAM's real nested-parens forces-output
    /// layout parses into the exact pressure/viscous components (±0.01 percent — exact here).
    #[test]
    fn test_read_patch_forces_parses_nested_parens_layout() {
        let case_dir = unique_dir("wing");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1.5 0.2 0.0) (0.05 0.01 0.0) (0 0 0)) ((0.3 0.1 0.02) (0.01 0.002 0.0) (0 0 0))",
        );

        let forces = read_patch_forces(&case_dir, "wing").unwrap();
        assert_eq!(forces.patch, "wing");
        assert_eq!(forces.force.pressure, [1.5, 0.2, 0.0]);
        assert_eq!(forces.force.viscous, [0.05, 0.01, 0.0]);
        assert_eq!(forces.moment.pressure, [0.3, 0.1, 0.02]);
        assert_eq!(forces.moment.viscous, [0.01, 0.002, 0.0]);
        let total = forces.force.total();
        assert!((total[0] - 1.55).abs() < 1e-9);
        assert!((total[1] - 0.21).abs() < 1e-9);
        assert_eq!(total[2], 0.0);

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-vVxfHwY: "wing", "fuselage", and "Total" — Total sums every patch's row.
    #[test]
    fn test_read_all_patch_forces_includes_a_total_row_summing_every_patch() {
        let case_dir = unique_dir("multi");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1.0 0.0 0.0) (0.1 0.0 0.0) (0 0 0)) ((0.0 0.0 0.0) (0.0 0.0 0.0) (0 0 0))",
        );
        write_forces_file(
            &case_dir,
            "fuselage",
            "1000 ((2.0 0.0 0.0) (0.2 0.0 0.0) (0 0 0)) ((0.0 0.0 0.0) (0.0 0.0 0.0) (0 0 0))",
        );

        let rows = read_all_patch_forces(&case_dir, &["wing".to_string(), "fuselage".to_string()])
            .unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].patch, "wing");
        assert_eq!(rows[1].patch, "fuselage");
        assert_eq!(rows[2].patch, "Total");
        assert_eq!(rows[2].force.pressure, [3.0, 0.0, 0.0]);
        assert!((rows[2].force.viscous[0] - 0.3).abs() < 1e-9);
        assert_eq!(rows[2].force.viscous[1], 0.0);
        assert_eq!(rows[2].force.viscous[2], 0.0);

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_read_patch_forces_is_incomplete_not_a_crash_when_file_is_missing() {
        let case_dir = unique_dir("missing");
        let result = read_patch_forces(&case_dir, "wing");
        assert_eq!(result, Err(PostProcessingError::Incomplete));
    }

    fn write_flat_force_and_moment_files(
        case_dir: &Path,
        patch: &str,
        force_line: &str,
        moment_line: &str,
    ) {
        let dir = case_dir
            .join("postProcessing")
            .join(format!("{patch}_forces"))
            .join("1000");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("force.dat"),
            format!("# Force\n# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z porous_x porous_y porous_z\n{force_line}\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("moment.dat"),
            format!("# Moment\n# Time total_x total_y total_z pressure_x pressure_y pressure_z viscous_x viscous_y viscous_z porous_x porous_y porous_z\n{moment_line}\n"),
        )
        .unwrap();
    }

    /// TOR-05-vVxfHwY: the exact `force.dat` a real OpenFOAM v2406 run with no porous zones
    /// writes — 10 columns (time, total, pressure, viscous), tab-separated header — reads into
    /// its pressure and viscous parts. (Copied from the wing-box validation run, Epic KkBQccl;
    /// the earlier 13-column fixture had hidden that real v2406 output could not be read.)
    #[test]
    fn test_tor_05_vvxfhwy_real_v2406_ten_column_force_file_is_read() {
        let case_dir = unique_dir("v2406-real");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let header = "# Force             \n# CofR              : (0.000000000000e+00 0.000000000000e+00 0.000000000000e+00)\n#\n# Time              \ttotal_x total_y total_z\tpressure_x pressure_y pressure_z\tviscous_x viscous_y viscous_z\n";
        let line = "55                   3.283003914710e-01 3.511446613982e-01 4.484427288178e-07 1.968660163405e-01 3.515679749480e-01 4.456564526578e-07 1.314343751306e-01 -4.233135498356e-04 2.786276160002e-09\n";
        std::fs::write(dir.join("force.dat"), format!("{header}{line}")).unwrap();
        std::fs::write(dir.join("moment.dat"), format!("{header}{line}")).unwrap();
        let forces = read_patch_forces(&case_dir, "wing").expect("real v2406 output is read");
        assert_eq!(
            forces.force.pressure,
            [1.968660163405e-01, 3.515679749480e-01, 4.456564526578e-07]
        );
        assert_eq!(
            forces.force.viscous,
            [1.314343751306e-01, -4.233135498356e-04, 2.786276160002e-09]
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-vVxfHwY: a last line the solver is still writing (no trailing newline) is never
    /// read, in either layout — the previous complete row is used.
    #[test]
    fn test_truncated_last_line_is_never_read_in_any_layout() {
        // OpenFOAM 11 nested: a porous line (19 numbers) cut after 13 numbers must not be read
        // as the 13-number no-porous layout; the previous complete row is used.
        let case_dir = unique_dir("truncated-nested");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let complete = "1 ((1 2 3) (4 5 6) (0 0 0)) ((7 8 9) (10 11 12) (0 0 0))\n";
        let cut = "2 ((10 20 30) (40 50 60) (70 80 90)) ((100 200 300) (400";
        std::fs::write(dir.join("forces.dat"), format!("# Time\n{complete}{cut}")).unwrap();
        let f = read_patch_forces(&case_dir, "wing").expect("previous complete row");
        assert_eq!(f.force.pressure, [1.0, 2.0, 3.0]);
        assert_eq!(f.moment.pressure, [7.0, 8.0, 9.0]);
        let _ = std::fs::remove_dir_all(&case_dir);

        // v2406 flat: a cut-off exponent (`2.78627` of `2.786276160002e-09`) is never read.
        let case_dir = unique_dir("truncated-flat");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let row1 = "1 1 1 1 0.5 0.5 0.5 0.5 0.5 2.786276160002e-09\n";
        let cut = "2 9 9 9 4 4 4 5 5 2.78627";
        std::fs::write(dir.join("force.dat"), format!("# Time\n{row1}{cut}")).unwrap();
        std::fs::write(dir.join("moment.dat"), format!("# Time\n{row1}")).unwrap();
        let f = read_patch_forces(&case_dir, "wing").expect("previous complete row");
        assert_eq!(f.force.viscous, [0.5, 0.5, 2.786276160002e-09]);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// v2406's force.dat and moment.dat are paired by time: when the solver has finished more
    /// rows of one than the other, the latest time both have is used for both.
    #[test]
    fn test_flat_force_and_moment_paired_by_latest_common_time() {
        let case_dir = unique_dir("flat-pairing");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let row = |t: u32, v: f64| format!("{t} 0 0 0 {v} {v} {v} 0 0 0\n");
        std::fs::write(
            dir.join("force.dat"),
            format!("# Time\n{}{}{}", row(1, 1.0), row(2, 2.0), row(3, 3.0)),
        )
        .unwrap();
        std::fs::write(
            dir.join("moment.dat"),
            format!("# Time\n{}{}", row(1, 10.0), row(2, 20.0)),
        )
        .unwrap();
        let f = read_patch_forces(&case_dir, "wing").expect("a common time");
        assert_eq!(f.force.pressure, [2.0, 2.0, 2.0], "force at time 2, not 3");
        assert_eq!(f.moment.pressure, [20.0, 20.0, 20.0]);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    fn set_age(path: &Path, secs: u64) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(secs))
            .unwrap();
    }

    /// A re-run in the same time directory writes `forces_0.dat` beside the earlier run's
    /// `forces.dat`; the newer file is read, not the earlier run's.
    #[test]
    fn test_rerun_suffixed_nested_file_is_read_over_the_earlier_one() {
        let case_dir = unique_dir("rerun-nested");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let line = |v: f64| format!("1 (({v} 0 0) (0 0 0)) ((0 0 0) (0 0 0))\n");
        std::fs::write(dir.join("forces.dat"), line(1.0)).unwrap();
        std::fs::write(dir.join("forces_0.dat"), line(2.0)).unwrap();
        set_age(&dir.join("forces.dat"), 3600);
        let f = read_patch_forces(&case_dir, "wing").unwrap();
        assert_eq!(f.force.pressure, [2.0, 0.0, 0.0]);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// v2406: a re-run's `force_1.dat` pairs with `moment_1.dat`, never with the earlier
    /// `moment.dat`; and a re-run from 0 beats an earlier run's higher time directory.
    #[test]
    fn test_rerun_suffixed_flat_files_pair_by_suffix_across_time_dirs() {
        let case_dir = unique_dir("rerun-flat");
        let post = case_dir.join("postProcessing/wing_forces");
        let row = |v: f64| format!("1 0 0 0 {v} {v} {v} 0 0 0\n");
        for (time, suffix, v, age) in [
            ("500", "", 5.0, 7200),
            ("0", "", 1.0, 3600),
            ("0", "_1", 9.0, 0),
        ] {
            let dir = post.join(time);
            std::fs::create_dir_all(&dir).unwrap();
            for base in ["force", "moment"] {
                let path = dir.join(format!("{base}{suffix}.dat"));
                let value = if base == "moment" { v * 10.0 } else { v };
                std::fs::write(&path, row(value)).unwrap();
                set_age(&path, age);
            }
        }
        let f = read_patch_forces(&case_dir, "wing").unwrap();
        assert_eq!(f.force.pressure, [9.0; 3]);
        assert_eq!(f.moment.pressure, [90.0; 3]);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Only `<base>.dat` and `<base>_<suffix>.dat` are outputs; `forcesSummary.dat` is not.
    #[test]
    fn test_output_suffix_accepts_only_plain_and_underscore_names() {
        assert_eq!(output_suffix("forces.dat", "forces"), Some(""));
        assert_eq!(output_suffix("forces_0.dat", "forces"), Some("_0"));
        assert_eq!(output_suffix("forcesSummary.dat", "forces"), None);
        assert_eq!(output_suffix("forces.dat", "force"), None);
        assert_eq!(output_suffix("force_2.dat", "force"), Some("_2"));
    }

    /// TOR-05-vVxfHwY: the exact `forces.dat` a real OpenFOAM 11 run with no porous zones writes
    /// — `((p) (v)) ((p) (v))`, 13 numbers — reads into its pressure and viscous parts. (Copied
    /// from the wing-box validation run, Epic KkBQccl; the earlier fixture carried a porous
    /// group and had hidden that real OpenFOAM 11 output could not be read.)
    #[test]
    fn test_tor_05_vvxfhwy_real_openfoam11_forces_file_without_porous_is_read() {
        let case_dir = unique_dir("of11-real");
        let dir = case_dir.join("postProcessing/wing_forces/0");
        std::fs::create_dir_all(&dir).unwrap();
        let text = "# Forces            \n# CofR              : (0.000000000000e+00 0.000000000000e+00 0.000000000000e+00)\n# Time              forces(pressure viscous)\tmoments(pressure viscous)\n52                  \t((1.958586392485e-01 3.494551059696e-01 7.101277579580e-07) (1.312122878862e-01 -4.254677471931e-04 1.086887293518e-09)) ((-3.494553669441e-02 1.958517380920e-02 3.168554779660e-01) (4.254681918455e-05 1.312123848731e-02 -3.713964238247e-03))\n";
        std::fs::write(dir.join("forces.dat"), text).unwrap();
        let forces = read_patch_forces(&case_dir, "wing").expect("real OpenFOAM 11 output is read");
        assert_eq!(
            forces.force.pressure,
            [1.958586392485e-01, 3.494551059696e-01, 7.101277579580e-07]
        );
        assert_eq!(
            forces.force.viscous,
            [1.312122878862e-01, -4.254677471931e-04, 1.086887293518e-09]
        );
        assert_eq!(
            forces.moment.pressure,
            [-3.494553669441e-02, 1.958517380920e-02, 3.168554779660e-01]
        );
        assert_eq!(
            forces.moment.viscous,
            [4.254681918455e-05, 1.312123848731e-02, -3.713964238247e-03]
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-vVxfHwY: ESI OpenFOAM v2406's separate `force.dat`/`moment.dat` flat layout
    /// parses into the exact pressure/viscous components, same as the nested-parens layout.
    #[test]
    fn test_read_patch_forces_parses_esi_v2406_flat_force_and_moment_files() {
        let case_dir = unique_dir("esi-flat");
        // total(3) pressure(3) viscous(3) porous(3) — total/porous are present but ignored.
        write_flat_force_and_moment_files(
            &case_dir,
            "wing",
            "1000 1.55 0.21 0.0 1.5 0.2 0.0 0.05 0.01 0.0 0 0 0",
            "1000 0.31 0.102 0.02 0.3 0.1 0.02 0.01 0.002 0.0 0 0 0",
        );

        let forces = read_patch_forces(&case_dir, "wing").unwrap();
        assert_eq!(forces.patch, "wing");
        assert_eq!(forces.force.pressure, [1.5, 0.2, 0.0]);
        assert_eq!(forces.force.viscous, [0.05, 0.01, 0.0]);
        assert_eq!(forces.moment.pressure, [0.3, 0.1, 0.02]);
        assert_eq!(forces.moment.viscous, [0.01, 0.002, 0.0]);

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-vVxfHwY: the OpenFOAM 11 nested-parens layout is still tried first and still
    /// works when only it is present (no `force.dat`/`moment.dat` alongside it).
    #[test]
    fn test_read_patch_forces_still_parses_nested_layout_when_flat_files_are_absent() {
        let case_dir = unique_dir("of11-only");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1.5 0.2 0.0) (0.05 0.01 0.0) (0 0 0)) ((0.3 0.1 0.02) (0.01 0.002 0.0) (0 0 0))",
        );
        assert!(!case_dir
            .join("postProcessing/wing_forces/1000/force.dat")
            .exists());

        let forces = read_patch_forces(&case_dir, "wing").unwrap();
        assert_eq!(forces.force.pressure, [1.5, 0.2, 0.0]);

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Reviewer follow-up: when neither layout's output exists for a patch, the caller gets a
    /// named message identifying the patch — not a silently empty table.
    #[test]
    fn test_read_all_patch_forces_names_the_patch_when_no_output_exists_for_it() {
        let case_dir = unique_dir("named-error");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1.0 0.0 0.0) (0.0 0.0 0.0) (0 0 0)) ((0.0 0.0 0.0) (0.0 0.0 0.0) (0 0 0))",
        );
        // "fuselage" has no forces output at all — neither forces.dat nor force.dat/moment.dat.

        let result =
            read_all_patch_forces(&case_dir, &["wing".to_string(), "fuselage".to_string()]);
        let message = result.expect_err("fuselage has no forces output");
        assert!(message.contains("fuselage"));
        assert!(message.contains("Re-write the case in Case Setup"));

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    fn write_control_dict(case_dir: &Path, blocks: &[(&str, &str, &str)]) {
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        let mut text =
            String::from("application simpleFoam;\n// a comment { with braces }\nfunctions\n{\n");
        for (patch, cofr, rho_inf) in blocks {
            text.push_str(&format!(
                "    {patch}_forces\n    {{\n        type forces;\n        libs (\"libforces.so\");\n        patches ({patch});\n        rho rhoInf;\n        rhoInf {rho_inf};\n        CofR {cofr};\n    }}\n"
            ));
        }
        text.push_str("}\n");
        std::fs::write(case_dir.join("system/controlDict"), text).unwrap();
    }

    /// TOR-05-vVxfHwY "moments about the project moment centre": the centre is read from each
    /// patch's `forces` block in `system/controlDict` — a non-zero one included.
    #[test]
    fn test_read_forces_settings_reads_cofr_and_rho_inf_from_control_dict() {
        let case_dir = unique_dir("settings");
        write_control_dict(
            &case_dir,
            &[
                ("wing", "(0.25 -0.5 1.5)", "1"),
                ("fuselage", "(0.25 -0.5 1.5)", "1"),
            ],
        );
        let settings =
            read_forces_settings(&case_dir, &["wing".to_string(), "fuselage".to_string()]).unwrap();
        assert_eq!(settings.moment_centre, [0.25, -0.5, 1.5]);
        assert_eq!(settings.rho_inf, Some(1.0));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    #[test]
    fn test_read_forces_settings_refuses_missing_block_and_mismatched_centres() {
        let case_dir = unique_dir("settings-bad");
        write_control_dict(&case_dir, &[("wing", "(0 0 0)", "1")]);
        let message =
            read_forces_settings(&case_dir, &["wing".to_string(), "fuselage".to_string()])
                .unwrap_err();
        assert!(message.contains("fuselage_forces"), "{message}");
        assert!(message.contains(REWRITE_AND_RERUN), "{message}");

        write_control_dict(
            &case_dir,
            &[("wing", "(0 0 0)", "1"), ("fuselage", "(1 0 0)", "1")],
        );
        let message =
            read_forces_settings(&case_dir, &["wing".to_string(), "fuselage".to_string()])
                .unwrap_err();
        assert!(message.contains("different moment centres"), "{message}");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// Units are decided from the case's pressure units and rhoInf — never assumed.
    #[test]
    fn test_read_force_breakdown_states_units_from_pressure_and_rho_inf() {
        let case_dir = unique_dir("units");
        write_control_dict(&case_dir, &[("wing", "(0 0 0)", "1")]);
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1 2 3) (4 5 6) (0 0 0)) ((7 8 9) (10 11 12) (0 0 0))",
        );
        let wing = ["wing".to_string()];
        let ForceBreakdownState::Ready(b) = read_force_breakdown(&case_dir, &wing, "m²/s²")
        else {
            panic!("expected a ready breakdown");
        };
        assert_eq!(b.units, ForceUnits::PerUnitDensity);
        assert_eq!(b.units.force_unit(), "m⁴/s²");
        assert_eq!(b.rows.len(), 2);
        let ForceBreakdownState::Ready(b) = read_force_breakdown(&case_dir, &wing, "Pa") else {
            panic!("expected a ready breakdown");
        };
        assert_eq!(b.units, ForceUnits::Newtons);
        assert!(matches!(
            read_force_breakdown(&case_dir, &wing, "(units unknown)"),
            ForceBreakdownState::Unavailable(_)
        ));
        assert_eq!(
            read_force_breakdown(&case_dir, &[], "Pa"),
            ForceBreakdownState::NoWallPatches
        );
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// A controlDict as Case Setup writes it with monitoring on: the density marker in each
    /// block, plus `forceCoeffs1` with the case's axes.
    fn write_marked_control_dict(case_dir: &Path, rho_inf: &str) {
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        let text = format!(
            "application simpleFoam;\nfunctions\n{{\n    wing_forces\n    {{\n        {DENSITY_MARKER}\n        type forces;\n        patches (wing);\n        rho rhoInf;\n        rhoInf {rho_inf};\n        CofR (0.25 0 0.05);\n    }}\n    forceCoeffs1\n    {{\n        {DENSITY_MARKER}\n        type forceCoeffs;\n        patches (wing);\n        rho rhoInf;\n        rhoInf {rho_inf};\n        liftDir (0 0 1);\n        dragDir (1 0 0);\n        pitchAxis (0 1 0);\n        CofR (0.25 0 0.05);\n    }}\n}}\n"
        );
        std::fs::write(case_dir.join("system/controlDict"), text).unwrap();
    }

    /// TOR-05-38fDxPS: a case whose controlDict has no force function object for any wall patch
    /// (monitoring was off) is its own state — not "No forces output found".
    #[test]
    fn test_tor_05_38fdxps_no_forces_objects_is_monitoring_off() {
        let case_dir = unique_dir("monitoring-off");
        std::fs::create_dir_all(case_dir.join("system")).unwrap();
        std::fs::write(
            case_dir.join("system/controlDict"),
            "application simpleFoam;\nfunctions\n{\n    residuals1\n    {\n        type solverInfo;\n    }\n}\n",
        )
        .unwrap();
        let wing = ["wing".to_string()];
        assert_eq!(
            read_force_breakdown(&case_dir, &wing, "m²/s²"),
            ForceBreakdownState::MonitoringOff
        );
        // With monitoring on but no output yet, it is still the named missing-output error.
        write_marked_control_dict(&case_dir, "1.225");
        assert!(matches!(
            read_force_breakdown(&case_dir, &wing, "m²/s²"),
            ForceBreakdownState::Unavailable(m) if m.contains("No forces output found")
        ));
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-OmeMQqU: a Case Setup density of exactly 1 kg/m³ (marked) gives N and N·m, not
    /// "per unit density"; an unmarked legacy `rhoInf 1` still reads as per unit density.
    #[test]
    fn test_tor_05_omemqqu_density_one_with_marker_is_newtons() {
        let case_dir = unique_dir("density-one");
        write_marked_control_dict(&case_dir, "1");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1 2 3) (4 5 6) (0 0 0)) ((7 8 9) (10 11 12) (0 0 0))",
        );
        let wing = ["wing".to_string()];
        let ForceBreakdownState::Ready(b) = read_force_breakdown(&case_dir, &wing, "m²/s²")
        else {
            panic!("expected a ready breakdown");
        };
        assert_eq!(b.units, ForceUnits::ScaledByRhoInf(1.0));
        assert_eq!(b.units.force_unit(), "N");
        assert_eq!(b.units.moment_unit(), "N·m");
        assert_eq!(b.moment_centre, [0.25, 0.0, 0.05]);

        write_control_dict(&case_dir, &[("wing", "(0 0 0)", "1")]);
        let ForceBreakdownState::Ready(b) = read_force_breakdown(&case_dir, &wing, "m²/s²")
        else {
            panic!("expected a ready breakdown");
        };
        assert_eq!(b.units, ForceUnits::PerUnitDensity, "legacy unmarked case");
        assert_eq!(b.axes, None, "no forceCoeffs1, no assumed axes");
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-iCIHWPF: with drag (1, 0, 0), lift (0, 0, 1), pitch (0, 1, 0), each row's Drag is
    /// F·(1,0,0), Lift F·(0,0,1), Pitching moment M·(0,1,0) — F and M the row's total vectors —
    /// within 1e-9 of their magnitudes, for the patch and the Total row.
    #[test]
    fn test_tor_05_icihwpf_axis_components_from_vectors() {
        let case_dir = unique_dir("axes");
        write_marked_control_dict(&case_dir, "1.225");
        write_forces_file(
            &case_dir,
            "wing",
            "1000 ((1.5 -2 3) (0.25 0.5 -0.75) (0 0 0)) ((7 -8 9) (1 2 3) (0 0 0))",
        );
        let wing = ["wing".to_string()];
        let ForceBreakdownState::Ready(b) = read_force_breakdown(&case_dir, &wing, "m²/s²")
        else {
            panic!("expected a ready breakdown");
        };
        let axes = b.axes.expect("axes from forceCoeffs1");
        assert_eq!(axes.drag, [1.0, 0.0, 0.0]);
        assert_eq!(axes.lift, [0.0, 0.0, 1.0]);
        assert_eq!(axes.pitch, [0.0, 1.0, 0.0]);
        for row in &b.rows {
            let f = row.force.total();
            let m = row.moment.total();
            let c = axes.components(row);
            let mag = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((c.drag - f[0]).abs() <= 1e-9 * mag(f), "{}", row.patch);
            assert!((c.lift - f[2]).abs() <= 1e-9 * mag(f), "{}", row.patch);
            assert!(
                (c.pitching_moment - m[1]).abs() <= 1e-9 * mag(m),
                "{}",
                row.patch
            );
        }
        assert_eq!(b.rows.last().unwrap().patch, "Total");
        let _ = std::fs::remove_dir_all(&case_dir);
    }
}
