//! Writes a `forces` function object per wall patch into `system/controlDict` — the per-patch
//! pressure/viscous force and moment output the Force Breakdown table reads
//! (`post_processing::forces_reader`, TOR-05-vVxfHwY) — with the moment centre and freestream
//! density the user set in Case Setup (TOR-03-vR41Xtr, TOR-03-CalFuzr). Inserted into the shared
//! top-level `functions {}` block (`functions_block`) alongside `forceCoeffs1`, never rewriting
//! `controlDict`'s other content.

use crate::wizard_state::ForceReferences;
use std::path::Path;

/// Issue #39 / TOR-05-OmeMQqU: the comment line every force function object ORION writes
/// carries. It records that `rhoInf` is the freestream density the user entered (so the forces
/// are in N and moments in N·m, even when that density is exactly 1 kg/m³), which tells such a
/// case apart from one written before Epic KkBQccl, whose `rhoInf 1` meant per-unit-density
/// (kinematic) values. OpenFOAM ignores the comment; `forces_reader` reads it.
pub const DENSITY_MARKER: &str =
    "// ORION: rhoInf is the freestream density entered in Case Setup (kg/m^3)";

/// `DENSITY_MARKER` as force function objects written before the rename to ORION (StokesFOAM)
/// carry it; read, never written.
pub const LEGACY_DENSITY_MARKER: &str =
    "// StokesFOAM: rhoInf is the freestream density entered in Case Setup (kg/m^3)";

/// TOR-05-V23A6L9: the significant digits every force function object writes its output with —
/// enough for a 1e-9 relative comparison. v2406 honours this per-object entry; OpenFOAM 11 uses
/// the `controlDict` top-level `writePrecision`, which `dict_writer::write_case` raises to the
/// same value.
pub const FORCE_OUTPUT_PRECISION: u32 = 12;

/// Issue #97: the comment line every `<patch>_forces` block ORION writes carries, followed
/// by that block's own entry name — so switching monitoring off removes exactly the entries the
/// app wrote, even after their patch has left the mesh, and never a user's copy saved under
/// another name (its marker still names the original).
pub const OWNER_MARKER: &str = "// ORION: wrote this function object as ";

/// `OWNER_MARKER` as `<patch>_forces` blocks written before the rename to ORION (StokesFOAM)
/// carry it; read, never written.
pub const LEGACY_OWNER_MARKER: &str = "// StokesFOAM: wrote this function object as ";

/// Issue #97: whether the `functions` entry `name`, with block `body` (braces included), is a
/// `forces` function object ORION wrote — in any of the forms it has written:
/// - since issue #97: an `OWNER_MARKER` line naming `name` itself — and a block with any owner
///   marker is decided by it alone (issue #108);
/// - Epic KkBQccl (no owner marker): the `DENSITY_MARKER` line and `patches (<p>);` where
///   `name` is `<p>_forces`;
/// - before Epic KkBQccl (no marker): exactly the template written then for patch `<p>` —
///   `type forces`, `libs ("libforces.so")`, `patches (<p>)`, `rho rhoInf`, `rhoInf 1`,
///   `CofR (x y z)`, `writeControl writeTime`, `writeInterval 1`, and nothing else.
///
/// A block the user wrote or copied under another `_forces` name matches none of them.
pub fn is_orion_forces_entry(name: &str, body: &str) -> bool {
    let Some(patch) = name.strip_suffix("_forces") else {
        return false;
    };
    let lines: Vec<String> = body
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    // Issue #108: a block that carries an owner marker is decided by it alone — a user's copy
    // saved under another name (and perhaps pointed at another patch) still names the entry it
    // was copied from, so it is the user's, whatever the older rules below would say.
    let (owner, legacy_owner) = (OWNER_MARKER.trim_end(), LEGACY_OWNER_MARKER.trim_end());
    let owners: Vec<&str> = lines
        .iter()
        .filter_map(|l| {
            l.strip_prefix(owner)
                .or_else(|| l.strip_prefix(legacy_owner))
                .map(str::trim)
        })
        .collect();
    if !owners.is_empty() {
        return owners.contains(&name);
    }
    let own_patches = format!("patches ({patch});");
    if lines
        .iter()
        .any(|l| l == DENSITY_MARKER || l == LEGACY_DENSITY_MARKER)
        && lines.contains(&own_patches)
    {
        return true;
    }
    let cofr_ok = |l: &str| {
        l.strip_prefix("CofR (")
            .and_then(|r| r.strip_suffix(");"))
            .is_some_and(|v| {
                let parts: Vec<&str> = v.split(' ').collect();
                parts.len() == 3 && parts.iter().all(|p| p.parse::<f64>().is_ok())
            })
    };
    let template = [
        "{",
        "type forces;",
        "libs (\"libforces.so\");",
        own_patches.as_str(),
        "rho rhoInf;",
        "rhoInf 1;",
        "",
        "writeControl writeTime;",
        "writeInterval 1;",
        "}",
    ];
    lines.len() == template.len()
        && lines
            .iter()
            .zip(template)
            .all(|(l, t)| if t.is_empty() { cofr_ok(l) } else { l == t })
}

/// The name of `patch`'s `forces` function object.
pub fn forces_entry_name(patch: &str) -> String {
    format!("{patch}_forces")
}

/// `[x, y, z]` as OpenFOAM vector text, at full `f64` precision (shortest exact form).
pub fn vector_text(v: [f64; 3]) -> String {
    format!("({} {} {})", v[0], v[1], v[2])
}

/// The `<patch>_forces` function-object block bodies, one per wall patch: moments about the
/// Case Setup moment centre (`CofR`, metres) and forces scaled by the Case Setup freestream
/// density (`rho rhoInf; rhoInf <ρ>;`). No surrounding `functions { }` of its own — the caller
/// inserts this into the shared block via `functions_block::insert_or_append_functions_entry`.
pub fn forces_function_object_text(wall_patches: &[String], refs: &ForceReferences) -> String {
    let mut text = String::new();
    for patch in wall_patches {
        text.push_str(&format!(
            concat!(
                "    {name}\n",
                "    {{\n",
                "        {owner}{name}\n",
                "        {marker}\n",
                "        type            forces;\n",
                "        libs            (\"libforces.so\");\n",
                "        patches         ({patch});\n",
                "        rho             rhoInf;\n",
                "        rhoInf          {rho};\n",
                "        CofR            {cofr};\n",
                "        pRef            {p_ref};\n",
                "        writePrecision  {precision};\n",
                "        writeControl    writeTime;\n",
                "        writeInterval   1;\n",
                "    }}\n",
            ),
            name = forces_entry_name(patch),
            owner = OWNER_MARKER,
            marker = DENSITY_MARKER,
            patch = patch,
            rho = refs.rho_inf,
            cofr = vector_text(refs.moment_centre_m),
            p_ref = refs.p_ref_pa,
            precision = FORCE_OUTPUT_PRECISION,
        ));
    }
    text
}

/// Replaces the `forces` function object of every patch in `wall_patches` in the case's
/// `system/controlDict` (written earlier by `meshing::case_writer`): any earlier
/// `<patch>_forces` entry is removed first, so a re-Solve with a changed moment centre or density
/// always writes the current values. Does nothing if there are no wall patches. Returns `Err`
/// with no file changed when any patch name is not a valid OpenFOAM word (a patch name becomes a
/// bareword list entry in the generated dict text).
pub fn write_forces_function_objects(
    case_dir: &Path,
    wall_patches: &[String],
    refs: &ForceReferences,
) -> std::io::Result<()> {
    if wall_patches.is_empty() {
        return Ok(());
    }
    for patch in wall_patches {
        if !crate::functions_block::is_valid_openfoam_word(patch) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                ui_text::tr!(
                    "case_writer.forces_function_object.patch_name_is_not_a_valid",
                    patch = patch
                ),
            ));
        }
    }
    let path = case_dir.join("system").join("controlDict");
    // In the real app flow, `meshing::case_writer` has already written a real `controlDict` by
    // the time this runs. If it hasn't (this crate exercised standalone, e.g. in its own
    // tests), start from an empty string rather than failing — the real flow's ordering means
    // that never happens outside a test.
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    for patch in wall_patches {
        text = crate::functions_block::remove_functions_entry(&text, &forces_entry_name(patch));
    }
    let entry = forces_function_object_text(wall_patches, refs);
    let new_text = crate::functions_block::insert_or_append_functions_entry(text, &entry);
    std::fs::write(&path, new_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_dir(label: &str) -> std::path::PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-forces-fo-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    fn refs(centre: [f64; 3], rho: f64) -> ForceReferences {
        ForceReferences {
            moment_centre_m: centre,
            rho_inf: rho,
            l_ref_m: 1.0,
            a_ref_m2: 0.2,
            drag_dir: [1.0, 0.0, 0.0],
            lift_dir: [0.0, 0.0, 1.0],
            pitch_axis: [0.0, 1.0, 0.0],
            p_ref_pa: 0.0,
        }
    }

    /// TOR-03-vR41Xtr / TOR-03-CalFuzr: one block per wall patch, with the moment centre in
    /// metres, `rho rhoInf` and the user's density, the density marker, and 12-digit output.
    #[test]
    fn test_tor_03_vr41xtr_calfuzr_forces_text_has_user_centre_and_density() {
        let text = forces_function_object_text(
            &["wing".to_string(), "fuselage".to_string()],
            &refs([0.25, 0.0, 0.05], 1.225),
        );
        assert!(text.contains("    wing_forces\n"));
        assert!(text.contains("    fuselage_forces\n"));
        assert!(text.contains("patches         (wing);"));
        assert!(text.contains("patches         (fuselage);"));
        assert_eq!(text.matches("CofR            (0.25 0 0.05);").count(), 2);
        assert_eq!(text.matches("rho             rhoInf;").count(), 2);
        assert_eq!(text.matches("rhoInf          1.225;").count(), 2);
        assert_eq!(text.matches(DENSITY_MARKER).count(), 2);
        assert_eq!(text.matches("writePrecision  12;").count(), 2);
    }

    #[test]
    fn test_write_forces_function_objects_appends_to_existing_controldict() {
        let dir = unique_dir("append");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "application simpleFoam;\n").unwrap();

        write_forces_function_objects(&dir, &["wing".to_string()], &refs([0.0; 3], 1.0)).unwrap();

        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert!(text.starts_with("application simpleFoam;\n"));
        assert!(text.contains("wing_forces"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A re-Solve with a changed moment centre or density replaces each patch's block — the
    /// old values never survive (they were skipped, never rewritten, before Epic KkBQccl).
    #[test]
    fn test_rewrite_replaces_changed_centre_and_density() {
        let dir = unique_dir("rewrite");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "application simpleFoam;\n").unwrap();
        let patches = ["wing".to_string()];
        write_forces_function_objects(&dir, &patches, &refs([0.0; 3], 1.0)).unwrap();
        write_forces_function_objects(&dir, &patches, &refs([0.5, 0.0, 0.0], 998.0)).unwrap();

        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(text.matches("\n    wing_forces\n").count(), 1, "{text}");
        assert!(text.contains("CofR            (0.5 0 0);"));
        assert!(text.contains("rhoInf          998;"));
        assert!(!text.contains("CofR            (0 0 0);"));
        assert_eq!(text.matches("functions").count(), 1, "{text}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_forces_function_objects_rejects_invalid_patch_name() {
        let dir = unique_dir("invalid");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "application simpleFoam;\n").unwrap();

        let result = write_forces_function_objects(
            &dir,
            &["wing; rm -rf".to_string()],
            &refs([0.0; 3], 1.0),
        );
        assert!(result.is_err());
        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(
            text, "application simpleFoam;\n",
            "no file change on rejection"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_forces_function_objects_does_nothing_with_no_wall_patches() {
        let dir = unique_dir("empty");
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/controlDict"), "application simpleFoam;\n").unwrap();

        write_forces_function_objects(&dir, &[], &refs([0.0; 3], 1.0)).unwrap();

        let text = std::fs::read_to_string(dir.join("system/controlDict")).unwrap();
        assert_eq!(text, "application simpleFoam;\n");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The rename to ORION: a block StokesFOAM wrote (old owner or density marker) is still the
    /// app's, and a user's copy under another name still is not.
    #[test]
    fn test_orion_rename_stokesfoam_blocks_are_still_ours() {
        let owned = format!("{{\n    {LEGACY_OWNER_MARKER}walls_forces\n    type forces;\n}}");
        assert!(is_orion_forces_entry("walls_forces", &owned));
        assert!(!is_orion_forces_entry("fin_forces", &owned));
        let dense = format!("{{\n    {LEGACY_DENSITY_MARKER}\n    patches (walls);\n}}");
        assert!(is_orion_forces_entry("walls_forces", &dense));
    }
}
