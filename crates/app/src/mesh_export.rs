//! INT-09 / INT-10: "Export mesh…" on the Mesh screen. The format follows the file name the user
//! chose in the native Save dialog: `.msh` is a Gmsh mesh (`meshing::mesh_formats`), `.vtu` a
//! VTK unstructured grid of the cells (`post_processing::vtk_export`) that ParaView opens, and
//! `.cgns` a CGNS file of the mesh with its patches (`meshing::cgns`).

use std::path::Path;

pub const GMSH_FILTER: (ui_text::Text, &[&str]) =
    (ui_text::text!("mesh_export.gmsh_mesh"), &["msh"]);
pub const VTK_FILTER: (ui_text::Text, &[&str]) = (
    ui_text::text!("mesh_export.vtk_unstructured_grid_paraview"),
    &["vtu"],
);
pub const CGNS_FILTER: (ui_text::Text, &[&str]) =
    (ui_text::text!("mesh_export.cgns_mesh"), &["cgns"]);

/// Writes the case's mesh to `path` in the format its extension names, and says what was
/// written (file name, cell and patch counts; no folder path) or the problem and the fix.
pub fn export(case_dir: &Path, path: &Path) -> Result<String, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase()) // path-ok: the extension only
        .unwrap_or_default();
    let summary = meshing::mesh_formats::MeshSummary::of_case(case_dir).map_err(|e| {
        ui_text::tr!(
            "mesh_export.could_not_read_the_mesh_mesh",
            trim_end_matches = e.trim_end_matches('.')
        )
    })?;
    if extension == "cgns" {
        meshing::cgns::export_cgns(case_dir, None, path).map_err(|e| {
            ui_text::tr!(
                "mesh_export.could_not_write_check_the_mesh",
                name = name,
                trim_end_matches = e.trim_end_matches('.')
            )
        })?;
        return Ok(ui_text::tr!(
            "mesh_export.exported_the_mesh_cells_patches_as",
            cells = summary.cells,
            patches = summary.patches.len(),
            name = name
        ));
    }
    let (kind, text) = match extension.as_str() {
        "msh" => (
            ui_text::tr!("mesh_export.gmsh"),
            meshing::mesh_formats::gmsh_text(case_dir).map_err(|e| {
                ui_text::tr!(
                    "mesh_export.could_not_convert_the_mesh_to",
                    trim_end_matches = e.trim_end_matches('.')
                )
            })?,
        ),
        "vtu" => {
            let mesh = post_processing::vtk_export::ExportMesh::load(case_dir).map_err(|e| {
                ui_text::tr!(
                    "mesh_export.could_not_read_the_mesh_mesh",
                    trim_end_matches = e.trim_end_matches('.')
                )
            })?;
            (
                "VTK",
                post_processing::vtk_export::vtu_text(
                    &mesh,
                    &post_processing::field_reader::ResultFields::default(),
                )?,
            )
        }
        _ => {
            return Err(ui_text::tr!(
                "mesh_export.has_no_format_orion_knows_name",
                name = name
            ))
        }
    };
    post_processing::vtk_export::write_atomic(path, &text).map_err(|e| {
        ui_text::tr!(
            "mesh_export.could_not_write_choose_a_folder",
            name = name,
            trim_end_matches = e.trim_end_matches('.')
        )
    })?;
    Ok(ui_text::tr!(
        "mesh_export.exported_the_mesh_cells_patches_as_2",
        cells = summary.cells,
        patches = summary.patches.len(),
        kind = kind,
        name = name
    ))
}

#[cfg(test)]
pub(crate) use test_support::one_hex_case_at;

#[cfg(test)]
mod test_support {
    use std::path::Path;

    fn header(class: &str, object: &str) -> String {
        format!(
            "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       {class};\n    object      {object};\n}}\n\n"
        )
    }

    /// A one-cell hexahedron mesh with two patches, in the files OpenFOAM writes.
    pub(crate) fn one_hex_case_at(case: &Path) {
        let dir = case.join("constant/polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let w = |name: &str, class: &str, body: &str| {
            std::fs::write(dir.join(name), format!("{}{body}", header(class, name))).unwrap();
        };
        w(
            "points",
            "vectorField",
            "8\n(\n(0 0 0)\n(1 0 0)\n(1 1 0)\n(0 1 0)\n(0 0 1)\n(1 0 1)\n(1 1 1)\n(0 1 1)\n)\n",
        );
        w(
            "faces",
            "faceList",
            "6\n(\n4(0 4 7 3)\n4(1 2 6 5)\n4(0 1 5 4)\n4(3 7 6 2)\n4(0 3 2 1)\n4(4 5 6 7)\n)\n",
        );
        w("owner", "labelList", "6\n(\n0\n0\n0\n0\n0\n0\n)\n");
        w("neighbour", "labelList", "0\n(\n)\n");
        w(
            "boundary",
            "polyBoundaryMesh",
            "2\n(\n    sides\n    {\n        type patch;\n        nFaces 4;\n        startFace 0;\n    }\n    ends\n    {\n        type wall;\n        nFaces 2;\n        startFace 4;\n    }\n)\n",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The format follows the extension; each file is a real one for its format, and the note
    /// names the file, the cell count and the patches but no folder.
    #[test]
    fn a_mesh_goes_out_as_gmsh_vtk_and_cgns() {
        let case = std::env::temp_dir().join(format!("orion-mesh-export-{}", std::process::id()));
        one_hex_case_at(&case);
        let out = case.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let note = export(&case, &out.join("cube.msh")).unwrap();
        assert!(
            note.contains("1 cells, 2 patches") && note.contains("cube.msh"),
            "{note}"
        );
        assert!(!note.contains(out.to_str().unwrap()), "{note}");
        let msh = std::fs::read_to_string(out.join("cube.msh")).unwrap();
        assert!(
            msh.contains("$MeshFormat") && msh.contains("sides"),
            "{msh}"
        );
        let note = export(&case, &out.join("cube.vtu")).unwrap();
        assert!(note.contains("VTK"), "{note}");
        let vtu = std::fs::read_to_string(out.join("cube.vtu")).unwrap();
        assert!(
            vtu.contains("<VTKFile") && vtu.contains("NumberOfCells=\"1\""),
            "{vtu}"
        );
        let note = export(&case, &out.join("cube.cgns")).unwrap();
        assert!(note.contains("CGNS"), "{note}");
        assert!(out.join("cube.cgns").is_file());
        let err = export(&case, &out.join("cube.step")).unwrap_err();
        assert!(err.contains(".msh for Gmsh, .vtu"), "{err}");
        assert!(!out.join("cube.step").exists());
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn no_mesh_says_to_mesh_first() {
        let dir = std::env::temp_dir().join(format!("orion-mesh-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let err = export(&dir, &dir.join("mesh.msh")).unwrap_err();
        assert!(err.contains("Mesh the case first"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
