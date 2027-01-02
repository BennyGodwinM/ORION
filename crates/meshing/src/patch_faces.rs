//! TOR-02-EioUsOx (issue #55): reads each patch's face count from the mesh's
//! `constant/polyMesh/boundary`. The "Named patches" mesh check fails when a patch named on the
//! Geometry Workspace ends up with 0 faces — the wing that never intersected a cell. That
//! check cannot be overridden (TOR-02-JUj2d4X).

use crate::quality_parser::{QualityCheck, NAMED_PATCHES};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundaryPatch {
    pub name: String,
    pub n_faces: usize,
    pub start_face: usize,
    /// The patch's `type` (`wall`, `patch`, `empty`, ...); empty when the file has none.
    pub patch_type: String,
}

/// Strips `//` line comments, `/* */` block comments, and the `FoamFile { … }` header.
fn strip_header_and_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("//") {
            rest = r.find('\n').map(|i| &r[i..]).unwrap_or("");
        } else if let Some(r) = rest.strip_prefix("/*") {
            rest = r.find("*/").map(|i| &r[i + 2..]).unwrap_or("");
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if let Some(start) = out.find("FoamFile") {
        if let Some(open) = out[start..].find('{') {
            if let Some(close) = out[start + open..].find('}') {
                out.replace_range(start..start + open + close + 1, "");
            }
        }
    }
    out
}

/// Parses the text of a `constant/polyMesh/boundary` file (the list of patch dictionaries).
pub fn parse_boundary(text: &str) -> Result<Vec<BoundaryPatch>, String> {
    let body = strip_header_and_comments(text);
    let open = body.find('(').ok_or(ui_text::tr!(
        "meshing.patch_faces.the_boundary_file_has_no_patch"
    ))?;
    let mut rest = &body[open + 1..];
    let mut patches = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.starts_with(')') {
            return Ok(patches);
        }
        if rest.is_empty() {
            return Err(
                ui_text::tr!("meshing.patch_faces.the_boundary_file_s_patch_list").to_string(),
            );
        }
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '{')
            .ok_or(ui_text::tr!(
                "meshing.patch_faces.a_boundary_patch_has_no_dictionary"
            ))?;
        let name = rest[..name_end].to_string();
        rest = rest[name_end..].trim_start();
        let Some(r) = rest.strip_prefix('{') else {
            return Err(ui_text::tr!(
                "meshing.patch_faces.boundary_patch_has_no_dictionary",
                name = name
            ));
        };
        let close = r.find('}').ok_or_else(|| {
            ui_text::tr!(
                "meshing.patch_faces.boundary_patch_dictionary_is_not_closed",
                name = name
            )
        })?;
        let dict = &r[..close];
        rest = &r[close + 1..];
        let mut n_faces = None;
        let mut start_face = None;
        let mut patch_type = String::new();
        for entry in dict.split(';') {
            let mut words = entry.split_whitespace();
            match (words.next(), words.next()) {
                (Some("nFaces"), Some(v)) => n_faces = v.parse::<usize>().ok(),
                (Some("startFace"), Some(v)) => start_face = v.parse::<usize>().ok(),
                (Some("type"), Some(v)) => patch_type = v.to_string(),
                _ => {}
            }
        }
        patches.push(BoundaryPatch {
            n_faces: n_faces.ok_or_else(|| {
                ui_text::tr!(
                    "meshing.patch_faces.boundary_patch_has_no_nfaces",
                    name = name
                )
            })?,
            start_face: start_face.ok_or_else(|| {
                ui_text::tr!(
                    "meshing.patch_faces.boundary_patch_has_no_startface",
                    name = name
                )
            })?,
            name,
            patch_type,
        });
    }
}

/// Reads `<case_dir>/constant/polyMesh/boundary`.
pub fn read_boundary(case_dir: &Path) -> Result<Vec<BoundaryPatch>, String> {
    let path = case_dir.join("constant/polyMesh/boundary");
    let text = crate::foam_files::read_case_text(&path)?;
    parse_boundary(&text)
}

/// TOR-02-EioUsOx: the message for a named patch the mesh does not resolve.
pub fn zero_faces_problem(patch: &str) -> String {
    ui_text::tr!(
        "meshing.patch_faces.patch_has_0_faces_the_mesh",
        patch = patch
    )
}

/// TOR-02-EioUsOx / TOR-02-JUj2d4X: the "Named patches" check over every patch named on the
/// Geometry Workspace (`named`, the patches that own geometry faces). It fails when any of them
/// has 0 faces in the mesh (a patch missing from `boundary` has 0), or when the boundary file
/// cannot be read. It is never overridable. `None` when nothing is named.
pub fn named_patches_check(case_dir: &Path, named: &[String]) -> Option<QualityCheck> {
    if named.is_empty() {
        return None;
    }
    let limit = ui_text::tr!("meshing.patch_faces.n_0_patches_with_0_faces").to_string();
    let boundary = match read_boundary(case_dir) {
        Ok(b) => b,
        Err(e) => {
            return Some(QualityCheck {
                name: NAMED_PATCHES.to_string(),
                value: named.len() as f64,
                value_text: "unknown".to_string(),
                limit,
                passed: false,
                overridable_blocked: true,
                problem: Some(ui_text::tr!(
                    "meshing.patch_faces.the_mesh_s_patch_list_could",
                    e = e
                )),
                ..QualityCheck::default()
            });
        }
    };
    let zero: Vec<&String> = named
        .iter()
        .filter(|n| {
            boundary
                .iter()
                .find(|p| &p.name == *n)
                .is_none_or(|p| p.n_faces == 0)
        })
        .collect();
    let problem = (!zero.is_empty()).then(|| {
        zero.iter()
            .map(|n| zero_faces_problem(n))
            .collect::<Vec<_>>()
            .join(" ")
    });
    Some(QualityCheck {
        name: NAMED_PATCHES.to_string(),
        value: zero.len() as f64,
        // Full-app test item 7: "0" alone read as "no named patches"; say what is counted.
        value_text: if zero.is_empty() {
            ui_text::tr!("meshing.patch_faces.all_named_have_faces", n = named.len()).to_string()
        } else {
            ui_text::tr!(
                "meshing.patch_faces.some_named_have_no_faces",
                zero = zero.len(),
                n = named.len()
            )
            .to_string()
        },
        limit,
        passed: zero.is_empty(),
        overridable_blocked: true,
        problem,
        ..QualityCheck::default()
    })
}

/// The patches named on the Geometry Workspace for a case `case_writer::write_case` wrote, read
/// back from the case itself: one `solid` per named patch in `constant/triSurface/geometry.stl`,
/// leaving out `UNNAMED_REGION` (faces no patch names). A headless run has no S-01 state, so it
/// takes the names from here for the same "Named patches" check the Mesh Workspace applies.
///
/// A case the app did not write (its `blockMeshDict` lacks `SI_LENGTHS_MARKER`, e.g. a prepared
/// motorBike-style case with its own `.obj`) has no patches named on S-01: the result is empty
/// and no Named patches check applies, as in the GUI with nothing named. A case the app did
/// write always has `geometry.stl`; if it is missing or unreadable that is an error, never "no
/// names" (no silent fallback).
pub fn named_patches_in_case(case_dir: &Path) -> Result<Vec<String>, String> {
    let block_mesh_dict = case_dir.join("system/blockMeshDict");
    let app_written = std::fs::read_to_string(&block_mesh_dict)
        .is_ok_and(|t| t.contains(crate::case_writer::SI_LENGTHS_MARKER));
    if !app_written {
        return Ok(Vec::new());
    }
    let path = case_dir.join("constant/triSurface/geometry.stl");
    let text = crate::foam_files::read_case_text(&path).map_err(|e| {
        ui_text::tr!(
            "meshing.patch_faces.every_case_orion_writes_has_this",
            e = e
        )
    })?;
    let mut names = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() == Some("solid") {
            if let Some(name) = words.next() {
                if name != crate::case_writer::UNNAMED_REGION && !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tor_02_eiousox_named_patches_read_back_from_the_written_case() {
        let dir = std::env::temp_dir().join(format!(
            "orion-named-patches-in-case-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(
            dir.join("system/blockMeshDict"),
            format!("{}\n", crate::case_writer::SI_LENGTHS_MARKER),
        )
        .unwrap();
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\nsolid geometry\nendsolid geometry\nsolid tail\nendsolid tail\n",
        )
        .unwrap();
        assert_eq!(
            named_patches_in_case(&dir).unwrap(),
            vec!["wing".to_string(), "tail".to_string()]
        );
        // PR #86 re-review: an app-written case (SI marker) whose geometry.stl is gone is an
        // error naming the file, never "nothing named".
        std::fs::remove_file(dir.join("constant/triSurface/geometry.stl")).unwrap();
        let why = named_patches_in_case(&dir).unwrap_err();
        assert!(why.contains("geometry.stl"), "{why}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// PR #86 review: a prepared snappy case the app did not write (no SI marker, its own
    /// `.obj`, no geometry.stl) has no S-01 named patches, so no Named patches check applies.
    #[test]
    fn test_tor_02_eiousox_case_not_written_by_the_app_has_no_named_patches() {
        let dir = std::env::temp_dir().join(format!(
            "orion-named-patches-foreign-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("constant/triSurface")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::write(dir.join("system/blockMeshDict"), "// a tutorial's dict\n").unwrap();
        std::fs::write(
            dir.join("constant/triSurface/motorBike.obj"),
            "o motorBike\n",
        )
        .unwrap();
        assert_eq!(named_patches_in_case(&dir).unwrap(), Vec::<String>::new());
        // Even a geometry.stl with solids in a foreign case is not S-01 naming.
        std::fs::write(
            dir.join("constant/triSurface/geometry.stl"),
            "solid wing\nendsolid wing\n",
        )
        .unwrap();
        assert_eq!(named_patches_in_case(&dir).unwrap(), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A boundary file in the form OpenFOAM v2406's snappyHexMesh writes.
    pub(crate) fn boundary_text(wing_faces: usize) -> String {
        format!(
            "/*--------------------------------*- C++ -*----------------------------------*\\\n\
             | =========                 |                                                 |\n\
             \\*---------------------------------------------------------------------------*/\n\
             FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    arch        \"LSB;label=32;scalar=64\";\n    class       polyBoundaryMesh;\n    location    \"constant/polyMesh\";\n    object      boundary;\n}}\n\
             // * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * //\n\n\
             2\n(\n    domain\n    {{\n        type            patch;\n        nFaces          2400;\n        startFace       22800;\n    }}\n    wing\n    {{\n        type            wall;\n        inGroups        1(wall);\n        nFaces          {wing_faces};\n        startFace       25200;\n    }}\n)\n\n\
             // ************************************************************************* //\n"
        )
    }

    #[test]
    fn test_parse_boundary_reads_names_counts_and_start_faces() {
        let patches = parse_boundary(&boundary_text(4416)).unwrap();
        assert_eq!(
            patches,
            vec![
                BoundaryPatch {
                    name: "domain".to_string(),
                    n_faces: 2400,
                    start_face: 22800,
                    patch_type: "patch".to_string(),
                },
                BoundaryPatch {
                    name: "wing".to_string(),
                    n_faces: 4416,
                    start_face: 25200,
                    patch_type: "wall".to_string(),
                },
            ]
        );
    }

    fn case_with_boundary(label: &str, text: Option<&str>) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-patch-faces-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        if let Some(text) = text {
            std::fs::write(dir.join("constant/polyMesh/boundary"), text).unwrap();
        }
        dir
    }

    /// TOR-02-EioUsOx: `wing` with 0 faces fails the Named patches check with the exact text,
    /// and the failure is not overridable.
    #[test]
    fn test_tor_02_eiousox_zero_face_patch_fails_named_patches() {
        let dir = case_with_boundary("zero", Some(&boundary_text(0)));
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        assert_eq!(check.name, "Named patches");
        assert!(!check.passed);
        assert!(check.overridable_blocked);
        assert_eq!(
            check.problem.as_deref(),
            Some(
                "Patch 'wing' has 0 faces: the mesh does not resolve this surface. Reduce the \
                 base cell size or raise the refinement level for 'wing' on the Mesh Workspace, then mesh again."
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-02-EioUsOx: a patch missing from the boundary entirely (the issue #55 mesh, which had
    /// only `domain`) also has 0 faces.
    #[test]
    fn test_tor_02_eiousox_missing_patch_counts_as_zero() {
        let only_domain = boundary_text(1).replace("wing", "other");
        let dir = case_with_boundary("missing", Some(&only_domain));
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        assert!(!check.passed);
        assert_eq!(check.value, 1.0);
        assert_eq!(check.value_text, "1 of 1 named with 0 faces");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_named_patch_with_faces_passes() {
        let dir = case_with_boundary("ok", Some(&boundary_text(4416)));
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        assert!(check.passed);
        assert_eq!(check.problem, None);
        // Full-app test item 7: the value says what is counted, not a bare "0".
        assert_eq!(check.value_text, "1 named, all with faces");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_unreadable_boundary_fails_with_cause() {
        let dir = case_with_boundary("unreadable", None);
        let check = named_patches_check(&dir, &["wing".to_string()]).unwrap();
        assert!(!check.passed);
        assert!(check
            .problem
            .unwrap()
            .starts_with("The mesh's patch list could not be read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_nothing_named_has_no_check() {
        assert_eq!(named_patches_check(Path::new("."), &[]), None);
    }
}
