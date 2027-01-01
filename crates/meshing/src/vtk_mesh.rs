//! MSH-35: the mesh written for ParaView by `foamToVTK` (`runner::MeshStage::FoamToVtk`), and
//! its cell count read back from the file, so the Mesh Workspace can show that the file has
//! exactly the mesh's cells.
//!
//! `foamToVTK -time constant -no-fields` (v2406 and OpenFOAM 11) writes
//! `VTK/<case>_0/internal.vtu` (the cells, polyhedra kept whole) and `VTK/<case>_0/boundary/`,
//! tied together by `VTK/<case>_0.vtm`, which is the file to open in ParaView.

use std::path::{Path, PathBuf};

/// The folder `foamToVTK` writes in, inside the case.
pub const VTK_FOLDER: &str = "VTK";

/// The ParaView files of the last export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VtkMeshFiles {
    /// `VTK/<case>_0.vtm`: the internal mesh and the boundary together.
    pub multiblock: PathBuf,
    /// `VTK/<case>_0/internal.vtu`: the cells.
    pub internal: PathBuf,
}

/// The files `foamToVTK` wrote for the case's mesh (`constant`, index 0), or `None` when there
/// are none.
pub fn find_files(case_dir: &Path) -> Option<VtkMeshFiles> {
    let vtk = case_dir.join(VTK_FOLDER);
    let mut found: Vec<VtkMeshFiles> = std::fs::read_dir(&vtk)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let internal = entry.path().join("internal.vtu");
            (name.ends_with("_0") && internal.is_file()).then(|| VtkMeshFiles {
                multiblock: vtk.join(format!("{name}.vtm")),
                internal,
            })
        })
        .collect();
    found.sort_by(|a, b| a.internal.cmp(&b.internal));
    found.pop()
}

/// The cell count of a VTK XML unstructured grid (`.vtu`): the sum of its pieces'
/// `NumberOfCells` — what ParaView shows as the number of cells on opening it. Only the XML
/// header is read; the data arrays after it are not.
pub fn vtu_cell_count(path: &Path) -> Result<u64, String> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(64 * 1024).read_to_end(&mut head))
        .map_err(|e| ui_text::tr!("meshing.vtk_mesh.the_vtk_file_could_not_be", e = e))?;
    let text = String::from_utf8_lossy(&head);
    if !text.contains("UnstructuredGrid") {
        return Err(ui_text::tr!("meshing.vtk_mesh.the_vtk_file_is_not_an").to_string());
    }
    let mut total = 0u64;
    let mut pieces = 0;
    for piece in text.split("<Piece").skip(1) {
        let tag = piece.split('>').next().unwrap_or("");
        let value = ["NumberOfCells='", "NumberOfCells=\""]
            .iter()
            .find_map(|key| {
                let rest = tag.split_once(key)?.1;
                rest.split(['\'', '"']).next()
            })
            .ok_or(ui_text::tr!("meshing.vtk_mesh.a_piece_of_the_vtk_file"))?;
        total += value.parse::<u64>().map_err(|_| {
            ui_text::tr!(
                "meshing.vtk_mesh.the_vtk_file_s_numberofcells_is",
                value = value
            )
        })?;
        pieces += 1;
    }
    if pieces == 0 {
        return Err(ui_text::tr!("meshing.vtk_mesh.the_vtk_file_has_no_pieces").to_string());
    }
    Ok(total)
}

/// The mesh's cell count as checkMesh printed it (`    cells:            24763` under
/// `Mesh stats`), from checkMesh's part of the log; `None` when it is not there.
pub fn checkmesh_cells(checkmesh_log: &str) -> Option<usize> {
    checkmesh_log.lines().find_map(|line| {
        line.trim()
            .strip_prefix("cells:")
            .and_then(|n| n.trim().parse().ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_case(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-vtk-mesh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The header foamToVTK v2406 writes (single quotes), and the double-quoted form other
    /// writers use; pieces add up.
    #[test]
    fn test_msh_35_reads_cell_count_from_vtu_header() {
        let case = temp_case("count");
        let one = case.join("one.vtu");
        std::fs::write(
            &one,
            "<?xml version='1.0'?>\n<VTKFile type='UnstructuredGrid' version='0.1'>\n  <UnstructuredGrid>\n    <Piece NumberOfPoints='29473' NumberOfCells='24763'>\n      <Points>\n",
        )
        .unwrap();
        assert_eq!(vtu_cell_count(&one), Ok(24763));
        let two = case.join("two.vtu");
        std::fs::write(
            &two,
            "<VTKFile type=\"UnstructuredGrid\"><UnstructuredGrid><Piece NumberOfPoints=\"8\" NumberOfCells=\"3\"></Piece><Piece NumberOfCells=\"4\" NumberOfPoints=\"9\"></Piece>",
        )
        .unwrap();
        assert_eq!(vtu_cell_count(&two), Ok(7));
        let poly = case.join("poly.vtp");
        std::fs::write(
            &poly,
            "<VTKFile type='PolyData'><PolyData><Piece NumberOfPolys='3'>",
        )
        .unwrap();
        assert!(vtu_cell_count(&poly).is_err());
        assert!(vtu_cell_count(&case.join("missing.vtu")).is_err());
        let _ = std::fs::remove_dir_all(&case);
    }

    #[test]
    fn test_msh_35_reads_checkmesh_cell_count() {
        let log = "Mesh stats\n    points:           29473\n    internal points:  0\n    faces:            79000\n    cells:            24763\n    faces per cell:   6.2\n";
        assert_eq!(checkmesh_cells(log), Some(24763));
        assert_eq!(checkmesh_cells("no stats"), None);
    }

    #[test]
    fn test_msh_35_finds_the_mesh_export() {
        let case = temp_case("find");
        assert_eq!(find_files(&case), None);
        let dir = case.join("VTK/mycase_0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("internal.vtu"), "x").unwrap();
        let files = find_files(&case).unwrap();
        assert_eq!(files.internal, dir.join("internal.vtu"));
        assert_eq!(files.multiblock, case.join("VTK/mycase_0.vtm"));
        let _ = std::fs::remove_dir_all(&case);
    }
}
