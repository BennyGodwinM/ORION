//! The generated mesh's cell/face topology, read from `constant/polyMesh`, and the failed-cell
//! sets `checkMesh` writes under `constant/polyMesh/sets/` — what turns a Mesh Check row into
//! exactly the cells that failed it, and those cells into viewport geometry. TOR-02-Yo3vqyT.
//!
//! Every file is read by `foam_files`, which reads `format ascii;` (through
//! `post_processing::poly_mesh`'s readers and `quality_parser::parse_label_list`, which also
//! reads the one-line `N(a b c)` layout OpenFOAM writes for lists of 10 or fewer entries) and
//! `format binary;` (issue #112).

use crate::foam_files;
use crate::quality_parser::{self, QualityCheck, SetKind};
use geometry::mesh::TriangleMesh;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct PolyTopology {
    pub points: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
    pub owner: Vec<usize>,
    pub neighbour: Vec<usize>,
}

/// The viewport geometry for a set of highlighted cells: every face bounding one of `cells`,
/// fan-triangulated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellHighlight {
    /// The highlighted cells, sorted.
    pub cells: Vec<usize>,
    /// Every face that bounds at least one highlighted cell, sorted.
    pub faces: Vec<usize>,
    pub mesh: TriangleMesh,
}

impl PolyTopology {
    /// Issue #38: the case is written in metres, but the geometry it overlays in the viewport
    /// (and the sharp feature edges Suggested Fix measures against) stays in the project's
    /// unit. This converts every point from metres into `unit`, so highlighted cells and cell
    /// centres sit on the geometry in every unit system.
    pub fn into_unit(mut self, unit: crate::case_writer::LengthUnit) -> Self {
        for p in &mut self.points {
            *p = p.map(|c| unit.from_metres(c));
        }
        self
    }

    /// Reads `case_dir/constant/polyMesh/{points,faces,owner,neighbour}` and checks every index
    /// is in range, so later lookups can't panic on a truncated or hand-edited mesh.
    pub fn load(case_dir: &Path) -> Result<Self, String> {
        let dir = case_dir.join("constant").join("polyMesh");
        let points = foam_files::read_points(&dir.join("points")).map_err(|e| e.to_string())?;
        let faces = foam_files::read_faces(&dir.join("faces")).map_err(|e| e.to_string())?;
        let owner = foam_files::read_labels(&dir.join("owner")).map_err(|e| e.to_string())?;
        let neighbour =
            foam_files::read_labels(&dir.join("neighbour")).map_err(|e| e.to_string())?;
        let topology = Self {
            points,
            faces,
            owner,
            neighbour,
        };
        topology.validate()?;
        Ok(topology)
    }

    fn validate(&self) -> Result<(), String> {
        if self.owner.len() != self.faces.len() {
            return Err(format!(
                "constant/polyMesh/owner has {} entries for {} faces",
                self.owner.len(),
                self.faces.len()
            ));
        }
        if self.neighbour.len() > self.faces.len() {
            return Err("constant/polyMesh/neighbour has more entries than faces".to_string());
        }
        if self.faces.iter().flatten().any(|&p| p >= self.points.len()) {
            return Err("constant/polyMesh/faces names a point that does not exist".to_string());
        }
        // A cell owns at least one face, so a cell index at or above the face count is corrupt;
        // rejecting it keeps `n_cells` from overflowing or sizing buffers from hostile input.
        if self
            .owner
            .iter()
            .chain(self.neighbour.iter())
            .any(|&cell| cell >= self.faces.len())
        {
            return Err(
                "constant/polyMesh/owner or neighbour names a cell index larger than the mesh"
                    .to_string(),
            );
        }
        Ok(())
    }

    pub fn n_cells(&self) -> usize {
        self.owner
            .iter()
            .chain(self.neighbour.iter())
            .max()
            .map_or(0, |m| m + 1)
    }

    /// The cells on either side of each face in `faces` (owner, and neighbour for an internal
    /// face) — how a `checkMesh` face set becomes the cells that failed the check.
    pub fn cells_of_faces(&self, faces: &[usize]) -> Result<Vec<usize>, String> {
        let mut cells = BTreeSet::new();
        for &f in faces {
            let owner = *self
                .owner
                .get(f)
                .ok_or_else(|| format!("face {f} does not exist in this mesh"))?;
            cells.insert(owner);
            if let Some(&n) = self.neighbour.get(f) {
                cells.insert(n);
            }
        }
        Ok(cells.into_iter().collect())
    }

    /// Every face bounding at least one of `cells`, sorted.
    pub fn faces_of_cells(&self, cells: &[usize]) -> Vec<usize> {
        let wanted: BTreeSet<usize> = cells.iter().copied().collect();
        (0..self.faces.len())
            .filter(|&f| {
                wanted.contains(&self.owner[f])
                    || self.neighbour.get(f).is_some_and(|n| wanted.contains(n))
            })
            .collect()
    }

    /// The faces of exactly `cells`, fan-triangulated into a `TriangleMesh` the viewport draws
    /// highlighted.
    pub fn highlight_cells(&self, cells: &[usize]) -> CellHighlight {
        let mut sorted: Vec<usize> = cells.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let faces = self.faces_of_cells(&sorted);
        let mut mesh = TriangleMesh {
            vertices: Vec::new(),
            triangles: Vec::new(),
        };
        for &f in &faces {
            let base = mesh.vertices.len() as u32;
            for &p in &self.faces[f] {
                let [x, y, z] = self.points[p];
                mesh.vertices.push([x as f32, y as f32, z as f32]);
            }
            for k in 1..self.faces[f].len().saturating_sub(1) as u32 {
                mesh.triangles.push([base, base + k, base + k + 1]);
            }
        }
        CellHighlight {
            cells: sorted,
            faces,
            mesh,
        }
    }

    /// The center (mean of its distinct points) and size (bounding-box diagonal) of `cell`.
    pub fn cell_center_and_size(&self, cell: usize) -> ([f64; 3], f64) {
        let mut pts = BTreeSet::new();
        for f in self.faces_of_cells(&[cell]) {
            pts.extend(self.faces[f].iter().copied());
        }
        let mut center = [0.0; 3];
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for &p in &pts {
            for a in 0..3 {
                center[a] += self.points[p][a];
                min[a] = min[a].min(self.points[p][a]);
                max[a] = max[a].max(self.points[p][a]);
            }
        }
        let n = pts.len().max(1) as f64;
        let size = (0..3)
            .map(|a| (max[a] - min[a]).powi(2))
            .sum::<f64>()
            .sqrt();
        (center.map(|c| c / n), size)
    }
}

/// Reads the set `checkMesh` wrote for `check` and maps it to cell indices (face sets via
/// `cells_of_faces`). `Ok(empty)` for a check with no set file; an error names the missing or
/// unreadable file.
pub fn failed_cells_for_check(
    case_dir: &Path,
    topology: &PolyTopology,
    check: &QualityCheck,
) -> Result<Vec<usize>, String> {
    let Some((set_name, kind)) = quality_parser::set_for_check(&check.name) else {
        return Ok(Vec::new());
    };
    let path = case_dir
        .join("constant")
        .join("polyMesh")
        .join("sets")
        .join(set_name);
    let ids = foam_files::read_set(&path).map_err(|e| e.to_string())?;
    match kind {
        SetKind::Face => topology.cells_of_faces(&ids),
        SetKind::Cell => {
            let n_cells = topology.n_cells();
            if let Some(bad) = ids.iter().find(|&&c| c >= n_cells) {
                return Err(format!(
                    "constant/polyMesh/sets/{set_name} names cell {bad}, but the mesh has {n_cells} cells"
                ));
            }
            let mut cells: Vec<usize> = ids;
            cells.sort_unstable();
            cells.dedup();
            Ok(cells)
        }
    }
}

/// MSH-33: the cell and face sets under `constant/polyMesh/sets/` — those `checkMesh` wrote
/// and any the user made with `topoSet` — by file name, sorted. Point sets and other files are
/// left out; a missing folder is an empty list.
pub fn list_sets(case_dir: &Path) -> Vec<String> {
    let dir = case_dir.join("constant").join("polyMesh").join("sets");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| set_kind_of_file(&dir.join(name)).is_some())
        .collect();
    names.sort();
    names
}

/// The `class` a set file's header declares — `cellSet` or `faceSet` — or `None` for anything
/// else (a `pointSet`, an unreadable or headerless file). Only the header is inspected (binary
/// sets have an ascii header too).
fn set_kind_of_file(path: &Path) -> Option<SetKind> {
    use std::io::Read;
    let mut head = Vec::with_capacity(2048);
    std::fs::File::open(path)
        .ok()?
        .take(2048)
        .read_to_end(&mut head)
        .ok()?;
    let head = String::from_utf8_lossy(&head);
    head.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next() != Some("class") {
            return None;
        }
        match words.next()?.trim_end_matches(';') {
            "cellSet" => Some(SetKind::Cell),
            "faceSet" => Some(SetKind::Face),
            _ => None,
        }
    })
}

/// MSH-33: the cells of the set `name` under `constant/polyMesh/sets/` (a face set maps to the
/// cells that own or neighbour its faces), checked against the mesh. An error names the file
/// and the problem.
pub fn cells_of_named_set(
    case_dir: &Path,
    topology: &PolyTopology,
    name: &str,
) -> Result<Vec<usize>, String> {
    let path = case_dir
        .join("constant")
        .join("polyMesh")
        .join("sets")
        .join(name);
    let kind = set_kind_of_file(&path)
        .ok_or_else(|| format!("constant/polyMesh/sets/{name} is not a cellSet or faceSet"))?;
    let ids = foam_files::read_set(&path).map_err(|e| e.to_string())?;
    match kind {
        SetKind::Face => topology.cells_of_faces(&ids),
        SetKind::Cell => {
            let n_cells = topology.n_cells();
            if let Some(bad) = ids.iter().find(|&&c| c >= n_cells) {
                return Err(format!(
                    "constant/polyMesh/sets/{name} names cell {bad}, but the mesh has {n_cells} cells"
                ));
            }
            let mut cells = ids;
            cells.sort_unstable();
            cells.dedup();
            Ok(cells)
        }
    }
}

/// MSH-33: the failed cells of several checks as disjoint groups, in check order — a cell that
/// failed more than one check belongs to the first, so each cell is drawn in one colour only.
/// Groups left empty are dropped. Returns `(index into checks, cells)`.
pub fn disjoint_failed_cell_groups(checks: &[QualityCheck]) -> Vec<(usize, Vec<usize>)> {
    let mut taken = BTreeSet::new();
    let mut groups = Vec::new();
    for (i, check) in checks.iter().enumerate() {
        if check.passed {
            continue;
        }
        let cells: Vec<usize> = check
            .failed_cells
            .iter()
            .copied()
            .filter(|c| taken.insert(*c))
            .collect();
        if !cells.is_empty() {
            groups.push((i, cells));
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use stub_backend::fixtures;

    fn write_case(label: &str, files: &[(String, String)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-poly-topology-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, contents) in files {
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, contents).unwrap();
        }
        dir
    }

    /// TOR-02-Yo3vqyT: a face set maps to exactly the cells on either side of its faces, and
    /// highlighting those cells yields exactly their faces.
    #[test]
    fn test_face_set_maps_to_adjacent_cells_and_their_faces() {
        let mut files = fixtures::block_row_polymesh_files(6);
        files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        let dir = write_case("faceset", &files);
        let topology = PolyTopology::load(&dir).unwrap();
        assert_eq!(topology.n_cells(), 6);

        let check = QualityCheck {
            name: quality_parser::SKEWNESS.to_string(),
            passed: false,
            ..QualityCheck::default()
        };
        let cells = failed_cells_for_check(&dir, &topology, &check).unwrap();
        assert_eq!(cells, vec![3, 4]);

        let highlight = topology.highlight_cells(&cells);
        // Cells 3 and 4 share internal face 3; each has 4 side faces; plus internal faces 2
        // (cell 3's left) and 4 (cell 4's right): 11 distinct faces, 2 triangles each.
        assert_eq!(highlight.faces.len(), 11);
        assert_eq!(highlight.mesh.triangles.len(), 22);
        for f in &highlight.faces {
            let owner = topology.owner[*f];
            let neighbour = topology.neighbour.get(*f).copied();
            assert!(
                cells.contains(&owner) || neighbour.is_some_and(|n| cells.contains(&n)),
                "face {f} does not bound a highlighted cell"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-33.1: the cell and face sets under `sets/` are listed (a point set is not), and
    /// selecting one gives exactly the cells of the checkMesh failure set it holds.
    #[test]
    fn test_msh_33_list_and_select_named_sets() {
        let mut files = fixtures::block_row_polymesh_files(6);
        files.push(fixtures::set_file("faceSet", "skewFaces", &[3]));
        files.push(fixtures::set_file(
            "cellSet",
            "highAspectRatioCells",
            &[5, 1, 5],
        ));
        files.push(fixtures::set_file("cellSet", "myTopoSet", &[0]));
        files.push(fixtures::set_file("pointSet", "somePoints", &[0]));
        let dir = write_case("named-sets", &files);
        assert_eq!(
            list_sets(&dir),
            vec!["highAspectRatioCells", "myTopoSet", "skewFaces"]
        );
        let topology = PolyTopology::load(&dir).unwrap();
        assert_eq!(
            cells_of_named_set(&dir, &topology, "skewFaces").unwrap(),
            vec![3, 4]
        );
        assert_eq!(
            cells_of_named_set(&dir, &topology, "highAspectRatioCells").unwrap(),
            vec![1, 5]
        );
        let err = cells_of_named_set(&dir, &topology, "somePoints").unwrap_err();
        assert!(err.contains("not a cellSet or faceSet"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// MSH-33: failed cells grouped per check without overlap, first check wins; passed
    /// checks and emptied groups are dropped.
    #[test]
    fn test_msh_33_disjoint_groups_first_check_wins() {
        let check = |passed: bool, cells: &[usize]| QualityCheck {
            passed,
            failed_cells: cells.to_vec(),
            ..QualityCheck::default()
        };
        let checks = [
            check(false, &[3, 4]),
            check(true, &[9]),
            check(false, &[4, 5]),
            check(false, &[3]),
        ];
        assert_eq!(
            disjoint_failed_cell_groups(&checks),
            vec![(0, vec![3, 4]), (2, vec![5])]
        );
    }

    #[test]
    fn test_missing_set_file_is_a_named_error() {
        let dir = write_case("missing-set", &fixtures::block_row_polymesh_files(2));
        let topology = PolyTopology::load(&dir).unwrap();
        let check = QualityCheck {
            name: quality_parser::ASPECT_RATIO.to_string(),
            ..QualityCheck::default()
        };
        let err = failed_cells_for_check(&dir, &topology, &check).unwrap_err();
        assert!(err.contains("highAspectRatioCells"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_cell_index_beyond_the_face_count_is_rejected() {
        let topology = PolyTopology {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            faces: vec![vec![0, 1, 1, 0]],
            owner: vec![usize::MAX],
            neighbour: vec![],
        };
        let err = topology.validate().unwrap_err();
        assert!(err.contains("cell index"), "{err}");
    }
}
