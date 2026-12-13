//! Golden OpenFOAM output and on-disk mesh fixtures for fast tests.
//!
//! The `checkMesh` texts under `crates/stub-backend/fixtures/` follow the line formats OpenFOAM
//! v2406's `checkMesh -allGeometry` prints (`primitiveMeshCheck.C` / `polyMeshCheck.C` /
//! `checkGeometry.C`); OpenFOAM 11 prints the same lines for the checks the Mesh Check table
//! reads. Confirming them byte-for-byte against a live run is the nightly/weekly validation
//! gate's job (CLAUDE.md "Verification & Quality Gates").
//!
//! `block_row_polymesh_files` writes a real `constant/polyMesh` (points/faces/owner/neighbour/
//! boundary) for a row of unit hexahedra, in OpenFOAM's ascii list formats — including the
//! one-line `N(a b c)` form OpenFOAM uses for label lists of 10 or fewer entries.

/// A clean 6-cell mesh: every check passes; ends with "Mesh OK.".
pub const CHECKMESH_PASS: &str = include_str!("../fixtures/checkMesh-pass.txt");

/// The same 6-cell mesh failing exactly three Mesh Check rows — non-orthogonality (82.4 > 70),
/// skewness (5.1 > 4), and aspect ratio (1.2e+03 > 1000) — with the `<<Writing ... to set`
/// lines naming the sets `checkMesh` writes for them.
pub const CHECKMESH_FAIL_3: &str = include_str!("../fixtures/checkMesh-fail-3.txt");

/// Issue #81: real `checkMesh -allGeometry` output, copied verbatim from a StokesFOAM serial
/// mesh of the wing box (base 250 mm, `wing` 2/2, snap and layers) on OpenFOAM v2406 in WSL2.
/// Every named check is OK. The only `***` line is `Concave cells (using face planes)` (237
/// cells, snappyHexMesh's refinement-transition cells), so it ends with "Failed 1 mesh checks.".
pub const CHECKMESH_ALLGEOMETRY_SNAPPY_V2406: &str =
    include_str!("../fixtures/checkMesh-allGeometry-snappy-v2406.txt");

/// Issue #81 review: real `checkMesh -allGeometry` output (v2406, WSL2) of a bad mesh: a
/// blockMesh hex block sheared 80.5 degrees. Non-orthogonality 80.5, `***Max skewness = 6`,
/// and the advisory `***Cells with small determinant` (minimum 0); "Failed 2 mesh checks.".
pub const CHECKMESH_ALLGEOMETRY_SHEARED_V2406: &str =
    include_str!("../fixtures/checkMesh-allGeometry-sheared-v2406.txt");

/// Issue #81: the same case on OpenFOAM 11 (243 concave cells, "Failed 1 mesh checks.").
pub const CHECKMESH_ALLGEOMETRY_SNAPPY_OF11: &str =
    include_str!("../fixtures/checkMesh-allGeometry-snappy-of11.txt");

/// TOR-02-beIdTso / TOR-02-u3UOhXx: a parallel `snappyHexMesh -parallel -overwrite` run as
/// OpenFOAM v2406 prints it: the banner with its own `nProcs : 4` line, the castellation and
/// snap phases, and layer addition on the wall patches `wing` and `fuselage` ending in the
/// `snappyLayerDriver::printLayerInfo` summary table (`patch faces layers overall thickness`,
/// `[m] [%]`; OpenFOAM 11 prints the same table). The stub substitutes the real `-np` count
/// into the `nProcs` line (`StubBackend::with_golden_snappy_log`).
pub const SNAPPY_PARALLEL_LAYERS: &str =
    include_str!("../fixtures/snappyHexMesh-parallel-layers.txt");

/// Splits fixture text into the output lines a backend's `poll_output` returns.
pub fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn foam_header(class: &str, location: &str, object: &str) -> String {
    format!(
        "/*--------------------------------*- C++ -*----------------------------------*\\\n\
         | =========                 |                                                 |\n\
         \\*---------------------------------------------------------------------------*/\n\
         FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    arch        \"LSB;label=32;scalar=64\";\n    class       {class};\n    location    \"{location}\";\n    object      {object};\n}}\n\
         // * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * //\n\n"
    )
}

/// OpenFOAM's ascii label-list layout: one line `N(a b c)` for 10 or fewer entries, otherwise a
/// count line, `(`, one entry per line, `)`.
fn label_list(values: &[usize]) -> String {
    if values.len() <= 10 {
        let joined: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        format!("{}({})\n", values.len(), joined.join(" "))
    } else {
        let mut s = format!("{}\n(\n", values.len());
        for v in values {
            s.push_str(&format!("{v}\n"));
        }
        s.push_str(")\n");
        s
    }
}

/// The cell/face topology of `block_row_polymesh_files(n_cells)`, for tests that need to know
/// which faces bound which cells: `(points, faces, owner, neighbour)`. Cell `i` is the unit cube
/// `[i, i+1] x [0, 1] x [0, 1]`; internal face `j` (for `j < n_cells - 1`) is the `x = j + 1`
/// face between cells `j` (owner) and `j + 1` (neighbour); boundary faces follow, all in one
/// `domain` patch.
#[allow(clippy::type_complexity)]
pub fn block_row_topology(
    n_cells: usize,
) -> (Vec<[f64; 3]>, Vec<Vec<usize>>, Vec<usize>, Vec<usize>) {
    assert!(n_cells >= 1, "a block row needs at least one cell");
    let corner_yz = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let mut points = Vec::new();
    for i in 0..=n_cells {
        for (y, z) in corner_yz {
            points.push([i as f64, y, z]);
        }
    }
    let p = |i: usize, k: usize| 4 * i + k;
    let mut faces = Vec::new();
    let mut owner = Vec::new();
    let mut neighbour = Vec::new();
    for j in 0..n_cells - 1 {
        faces.push(vec![p(j + 1, 0), p(j + 1, 1), p(j + 1, 2), p(j + 1, 3)]);
        owner.push(j);
        neighbour.push(j + 1);
    }
    for i in 0..n_cells {
        faces.push(vec![p(i, 0), p(i + 1, 0), p(i + 1, 3), p(i, 3)]); // y = 0
        faces.push(vec![p(i, 1), p(i, 2), p(i + 1, 2), p(i + 1, 1)]); // y = 1
        faces.push(vec![p(i, 0), p(i, 1), p(i + 1, 1), p(i + 1, 0)]); // z = 0
        faces.push(vec![p(i, 3), p(i + 1, 3), p(i + 1, 2), p(i, 2)]); // z = 1
        owner.extend([i, i, i, i]);
    }
    faces.push(vec![p(0, 0), p(0, 3), p(0, 2), p(0, 1)]); // x = 0
    owner.push(0);
    faces.push(vec![
        p(n_cells, 0),
        p(n_cells, 1),
        p(n_cells, 2),
        p(n_cells, 3),
    ]); // x = n_cells
    owner.push(n_cells - 1);
    (points, faces, owner, neighbour)
}

/// `constant/polyMesh/{points,faces,owner,neighbour,boundary}` for `block_row_topology(n_cells)`,
/// as (case-relative path, file contents) pairs ready for `StubBackend::with_program_files`.
pub fn block_row_polymesh_files(n_cells: usize) -> Vec<(String, String)> {
    let (points, faces, owner, neighbour) = block_row_topology(n_cells);
    let dir = "constant/polyMesh";

    let mut points_text = foam_header("vectorField", dir, "points");
    points_text.push_str(&format!("{}\n(\n", points.len()));
    for [x, y, z] in &points {
        points_text.push_str(&format!("({x} {y} {z})\n"));
    }
    points_text.push_str(")\n");

    let mut faces_text = foam_header("faceList", dir, "faces");
    faces_text.push_str(&format!("{}\n(\n", faces.len()));
    for f in &faces {
        let joined: Vec<String> = f.iter().map(|v| v.to_string()).collect();
        faces_text.push_str(&format!("{}({})\n", f.len(), joined.join(" ")));
    }
    faces_text.push_str(")\n");

    let note = format!(
        "nPoints:{}  nCells:{}  nFaces:{}  nInternalFaces:{}",
        points.len(),
        n_cells,
        faces.len(),
        neighbour.len()
    );
    let mut owner_text = foam_header("labelList", dir, "owner").replace(
        "    object      owner;\n",
        &format!("    note        \"{note}\";\n    object      owner;\n"),
    );
    owner_text.push_str(&label_list(&owner));
    let mut neighbour_text = foam_header("labelList", dir, "neighbour");
    neighbour_text.push_str(&label_list(&neighbour));

    let n_internal = neighbour.len();
    let mut boundary_text = foam_header("polyBoundaryMesh", dir, "boundary");
    boundary_text.push_str(&format!(
        "1\n(\n    domain\n    {{\n        type            patch;\n        nFaces          {};\n        startFace       {n_internal};\n    }}\n)\n",
        faces.len() - n_internal
    ));

    vec![
        (format!("{dir}/points"), points_text),
        (format!("{dir}/faces"), faces_text),
        (format!("{dir}/owner"), owner_text),
        (format!("{dir}/neighbour"), neighbour_text),
        (format!("{dir}/boundary"), boundary_text),
    ]
}

/// PHY-23: writes the minimum a case needs to pass the pre-run check — `0/U` and `0/p` with
/// initial values (and no patches to condition) and a `system/fvSchemes` with every scheme
/// section — so a test that starts a run is not refused before its solver.
pub fn write_runnable_case_files(case_dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(case_dir.join("0"))?;
    std::fs::create_dir_all(case_dir.join("system"))?;
    for field in ["U", "p"] {
        std::fs::write(
            case_dir.join("0").join(field),
            "internalField uniform 0;\nboundaryField\n{\n}\n",
        )?;
    }
    let schemes: String = [
        "ddtSchemes",
        "gradSchemes",
        "divSchemes",
        "laplacianSchemes",
        "interpolationSchemes",
        "snGradSchemes",
    ]
    .iter()
    .map(|s| format!("{s} {{ default Gauss linear; }}\n"))
    .collect();
    std::fs::write(case_dir.join("system/fvSchemes"), schemes)
}

/// A `constant/polyMesh/sets/<name>` file as `checkMesh` writes it (`class faceSet;` or
/// `class cellSet;`), multi-line layout, as a (case-relative path, contents) pair.
pub fn set_file(class: &str, name: &str, ids: &[usize]) -> (String, String) {
    let location = "constant/polyMesh/sets";
    let mut text = foam_header(class, location, name);
    text.push_str(&format!("{}\n(\n", ids.len()));
    for id in ids {
        text.push_str(&format!("{id}\n"));
    }
    text.push_str(
        ")\n\n// ************************************************************************* //\n",
    );
    (format!("{location}/{name}"), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_block_row_topology_counts() {
        let (points, faces, owner, neighbour) = block_row_topology(6);
        assert_eq!(points.len(), 28);
        assert_eq!(faces.len(), 5 + 24 + 2);
        assert_eq!(owner.len(), faces.len());
        assert_eq!(neighbour, vec![1, 2, 3, 4, 5]);
        // Every cell is bounded by exactly 6 faces.
        for cell in 0..6 {
            let n = owner.iter().filter(|&&o| o == cell).count()
                + neighbour.iter().filter(|&&o| o == cell).count();
            assert_eq!(n, 6, "cell {cell}");
        }
    }

    #[test]
    fn test_short_label_lists_use_one_line_form() {
        let files = block_row_polymesh_files(6);
        let neighbour = &files
            .iter()
            .find(|(p, _)| p.ends_with("neighbour"))
            .unwrap()
            .1;
        assert!(neighbour.contains("5(1 2 3 4 5)\n"));
    }
}
