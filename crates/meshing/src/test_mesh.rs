//! A two-cell, one-layer hexahedral case on disk for the mesh-format tests.

use std::path::Path;

pub(crate) fn temp_case(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orion-su2-mesh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[allow(clippy::vec_init_then_push)]
pub(crate) fn write_case(dir: &Path) {
    // Two hexahedra side by side along x, one cell thick (z 0 to 1).
    let pm = dir.join("constant/polyMesh");
    std::fs::create_dir_all(&pm).unwrap();
    let head = |class: &str, object: &str, note: &str| {
        format!(
            "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    {note}\n    object {object};\n}}\n"
        )
    };
    let mut pts = String::new();
    for z in [0.0, 1.0] {
        for x in [0.0, 1.0, 2.0] {
            for y in [0.0, 1.0] {
                pts.push_str(&format!("({x} {y} {z})\n"));
            }
        }
    }
    // Index: z*6 + x*2 + y.
    std::fs::write(
        pm.join("points"),
        format!("{}12\n(\n{pts})\n", head("vectorField", "points", "")),
    )
    .unwrap();
    let v = |x: usize, y: usize, z: usize| z * 6 + x * 2 + y;
    // Faces: internal x=1 face, then the boundary: left, right, bottom (2), top (2),
    // frontAndBack (4 quads, two per z side).
    let quad = |a: usize, b: usize, c: usize, d: usize| format!("4({a} {b} {c} {d})\n");
    let mut faces: Vec<String> = Vec::new();
    faces.push(quad(v(1, 0, 0), v(1, 1, 0), v(1, 1, 1), v(1, 0, 1))); // 0 internal
    faces.push(quad(v(0, 0, 0), v(0, 0, 1), v(0, 1, 1), v(0, 1, 0))); // 1 left
    faces.push(quad(v(2, 0, 0), v(2, 1, 0), v(2, 1, 1), v(2, 0, 1))); // 2 right
    faces.push(quad(v(0, 0, 0), v(1, 0, 0), v(1, 0, 1), v(0, 0, 1))); // 3 wall cell 0
    faces.push(quad(v(1, 0, 0), v(2, 0, 0), v(2, 0, 1), v(1, 0, 1))); // 4 wall cell 1
    faces.push(quad(v(0, 1, 0), v(0, 1, 1), v(1, 1, 1), v(1, 1, 0))); // 5 top cell 0
    faces.push(quad(v(1, 1, 0), v(1, 1, 1), v(2, 1, 1), v(2, 1, 0))); // 6 top cell 1
                                                                      // z = 0 faces (outward -z): seen from +z they run clockwise.
    faces.push(quad(v(0, 0, 0), v(0, 1, 0), v(1, 1, 0), v(1, 0, 0))); // 7 cell 0
    faces.push(quad(v(1, 0, 0), v(1, 1, 0), v(2, 1, 0), v(2, 0, 0))); // 8 cell 1
    faces.push(quad(v(0, 0, 1), v(1, 0, 1), v(1, 1, 1), v(0, 1, 1))); // 9 z = 1
    faces.push(quad(v(1, 0, 1), v(2, 0, 1), v(2, 1, 1), v(1, 1, 1))); // 10
    std::fs::write(
        pm.join("faces"),
        format!(
            "{}11\n(\n{})\n",
            head("faceList", "faces", ""),
            faces.concat()
        ),
    )
    .unwrap();
    let owner = [0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1];
    let list = |v: &[usize]| {
        format!(
            "{}\n(\n{})\n",
            v.len(),
            v.iter().map(|x| format!("{x}\n")).collect::<String>()
        )
    };
    std::fs::write(
        pm.join("owner"),
        format!(
            "{}{}",
            head(
                "labelList",
                "owner",
                "note \"nPoints:12 nCells:2 nFaces:11 nInternalFaces:1\";"
            ),
            list(&owner)
        ),
    )
    .unwrap();
    std::fs::write(
        pm.join("neighbour"),
        format!("{}{}", head("labelList", "neighbour", ""), list(&[1])),
    )
    .unwrap();
    std::fs::write(
        pm.join("boundary"),
        format!(
            "{}4\n(\n    inlet {{ type patch; nFaces 1; startFace 1; }}\n    outlet {{ type patch; nFaces 1; startFace 2; }}\n    wall {{ type wall; nFaces 4; startFace 3; }}\n    frontAndBack {{ type empty; nFaces 4; startFace 7; }}\n)\n",
            head("polyBoundaryMesh", "boundary", "")
        ),
    )
    .unwrap();
}
