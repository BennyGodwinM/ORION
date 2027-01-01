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

/// Up to this many cells, `faces_of_cells` searches a list rather than a set.
const FEW_CELLS: usize = 8;

/// `work(from, to)` over `0..len` split into one chunk per core (one chunk when `len` is
/// small), the results in order.
fn in_parallel<T: Send>(len: usize, work: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 16)
        .min(len / 100_000 + 1);
    let chunk = len.div_ceil(threads);
    let work = &work;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (from, to) = ((t * chunk).min(len), ((t + 1) * chunk).min(len));
                scope.spawn(move || work(from, to))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a mesh scan thread panicked"))
            .collect()
    })
}

/// UIX-35: one cell's facts for the query panel (`PolyTopology::cell_query`).
#[derive(Clone, Debug, PartialEq)]
pub struct CellFacts {
    pub centroid: [f64; 3],
    pub volume: f64,
    pub max_non_orthogonality_deg: f64,
    /// The cell's faces (owner or neighbour), ascending.
    pub faces: Vec<usize>,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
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
            return Err(ui_text::tr!(
                "meshing.poly_topology.constant_polymesh_owner_has_entries_for",
                owner = self.owner.len(),
                faces = self.faces.len()
            ));
        }
        if self.neighbour.len() > self.faces.len() {
            return Err(
                ui_text::tr!("meshing.poly_topology.constant_polymesh_neighbour_has_more")
                    .to_string(),
            );
        }
        if self.faces.iter().flatten().any(|&p| p >= self.points.len()) {
            return Err(ui_text::tr!(
                "meshing.poly_topology.constant_polymesh_faces_names_a_point"
            )
            .to_string());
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
                ui_text::tr!("meshing.poly_topology.constant_polymesh_owner_or_neighbour")
                    .to_string(),
            );
        }
        Ok(())
    }

    /// How many faces are internal (they come first in the face list; the rest are boundary).
    pub fn n_internal_faces(&self) -> usize {
        self.neighbour.len()
    }

    pub fn n_cells(&self) -> usize {
        // UIX-35: split across cores; a 10-million-cell mesh has 40 million entries here.
        let largest = |cells: &[usize]| {
            in_parallel(cells.len(), |from, to| {
                cells[from..to].iter().max().copied()
            })
            .into_iter()
            .flatten()
            .max()
        };
        largest(&self.owner)
            .max(largest(&self.neighbour))
            .map_or(0, |m| m + 1)
    }

    /// The cells on either side of each face in `faces` (owner, and neighbour for an internal
    /// face) — how a `checkMesh` face set becomes the cells that failed the check.
    pub fn cells_of_faces(&self, faces: &[usize]) -> Result<Vec<usize>, String> {
        let mut cells = BTreeSet::new();
        for &f in faces {
            let owner = *self.owner.get(f).ok_or_else(|| {
                ui_text::tr!("meshing.poly_topology.face_does_not_exist_in_this", f = f)
            })?;
            cells.insert(owner);
            if let Some(&n) = self.neighbour.get(f) {
                cells.insert(n);
            }
        }
        Ok(cells.into_iter().collect())
    }

    /// Every face bounding at least one of `cells`, sorted.
    pub fn faces_of_cells(&self, cells: &[usize]) -> Vec<usize> {
        // UIX-35: one or a few cells (a click) take the quicker fixed-list pass.
        if cells.len() <= FEW_CELLS {
            let mut faces = self.faces_of_each(cells).concat();
            faces.sort_unstable();
            faces.dedup();
            return faces;
        }
        let wanted: BTreeSet<usize> = cells.iter().copied().collect();
        in_parallel(self.faces.len(), |from, to| {
            (from..to)
                .filter(|&f| {
                    wanted.contains(&self.owner[f])
                        || self.neighbour.get(f).is_some_and(|n| wanted.contains(n))
                })
                .collect::<Vec<usize>>()
        })
        .concat()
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

    /// UIX-35: the faces of each of `cells` (owner or neighbour), ascending, in one pass over
    /// the mesh split across the machine's cores (a 10-million-cell mesh has some 30 million
    /// faces; the query panel must update in under 200 ms).
    fn faces_of_each(&self, cells: &[usize]) -> Vec<Vec<usize>> {
        // One bit of `seen` per wanted cell (by its number modulo 64): almost every face is
        // ruled out by one test, before the list is searched.
        let seen = cells.iter().fold(0u64, |m, &c| m | 1 << (c % 64));
        let parts: Vec<Vec<Vec<usize>>> = in_parallel(self.faces.len(), |from, to| {
            let mut found = vec![Vec::new(); cells.len()];
            let mut take = |cell: usize, face: usize| {
                if seen & (1 << (cell % 64)) != 0 {
                    if let Some(i) = cells.iter().position(|&c| c == cell) {
                        found[i].push(face);
                    }
                }
            };
            for (k, &o) in self.owner[from..to].iter().enumerate() {
                take(o, from + k);
            }
            let n_internal = self.neighbour.len();
            if from < n_internal {
                for (k, &n) in self.neighbour[from..to.min(n_internal)].iter().enumerate() {
                    take(n, from + k);
                }
            }
            found
        });
        let mut out = vec![Vec::new(); cells.len()];
        for part in parts {
            for (i, faces) in part.into_iter().enumerate() {
                out[i].extend(faces);
            }
        }
        for faces in &mut out {
            faces.sort_unstable();
        }
        out
    }

    /// UIX-35: a polygon face's centre and area vector (the sum of its fan triangles' about the
    /// vertex average; it points out of the face's owner).
    pub fn face_centre_and_area(&self, face: usize) -> ([f64; 3], [f64; 3]) {
        let pts: Vec<[f64; 3]> = self.faces[face].iter().map(|&p| self.points[p]).collect();
        let n = pts.len().max(1) as f64;
        let mid = [0, 1, 2].map(|a| pts.iter().map(|p| p[a]).sum::<f64>() / n);
        let mut area = [0.0; 3];
        let mut centre = [0.0; 3];
        let mut total = 0.0;
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            let tri = cross(sub(a, mid), sub(b, mid)).map(|v| v * 0.5);
            let mag = norm(tri);
            for i in 0..3 {
                area[i] += tri[i];
                centre[i] += mag * (mid[i] + a[i] + b[i]) / 3.0;
            }
            total += mag;
        }
        let centre = if total > 0.0 {
            centre.map(|c| c / total)
        } else {
            mid
        };
        (centre, area)
    }

    /// UIX-35: a cell's volume and centroid from its faces (tetrahedra from a point inside it
    /// to each face's fan triangles, signed so the owner's outward faces count positive).
    fn volume_and_centroid(&self, cell: usize, faces: &[usize]) -> (f64, [f64; 3]) {
        let geometry: Vec<([f64; 3], [f64; 3], f64)> = faces
            .iter()
            .map(|&f| {
                let (c, s) = self.face_centre_and_area(f);
                let sign = if self.owner[f] == cell { 1.0 } else { -1.0 };
                (c, s, sign)
            })
            .collect();
        let n = geometry.len().max(1) as f64;
        let inside = [0, 1, 2].map(|a| geometry.iter().map(|g| g.0[a]).sum::<f64>() / n);
        let mut volume = 0.0;
        let mut moment = [0.0; 3];
        for (c, s, sign) in &geometry {
            // A pyramid from `inside` to the face: volume (d . S) / 3, centroid 3/4 of the way.
            let v = sign * dot(sub(*c, inside), *s) / 3.0;
            volume += v;
            for a in 0..3 {
                moment[a] += v * (0.75 * c[a] + 0.25 * inside[a]);
            }
        }
        let centroid = if volume.abs() > 0.0 {
            moment.map(|m| m / volume)
        } else {
            inside
        };
        (volume, centroid)
    }

    /// UIX-35: what the query panel shows about one cell: its centroid, volume, and the largest
    /// non-orthogonality (degrees) of its faces, as `checkMesh` measures it (the angle between
    /// a face's area vector and the line joining the two cell centres; for a boundary face,
    /// the line from the cell centre to the face centre).
    pub fn cell_query(&self, cell: usize) -> Result<CellFacts, String> {
        // A cell that no face names does not exist; no second pass to count the cells.
        let own = self.faces_of_each(&[cell]).remove(0);
        if own.is_empty() {
            return Err(ui_text::tr!(
                "meshing.poly_topology.cell_does_not_exist_in_this",
                cell = cell
            ));
        }
        let neighbours: Vec<usize> = own
            .iter()
            .filter_map(|&f| {
                let n = *self.neighbour.get(f)?;
                Some(if n == cell { self.owner[f] } else { n })
            })
            .collect();
        let mut wanted = vec![cell];
        wanted.extend(neighbours.iter().copied());
        wanted.dedup();
        let faces = self.faces_of_each(&wanted);
        let centres: Vec<[f64; 3]> = wanted
            .iter()
            .zip(&faces)
            .map(|(&c, f)| self.volume_and_centroid(c, f).1)
            .collect();
        let centre_of = |c: usize| centres[wanted.iter().position(|&x| x == c).unwrap_or(0)];
        let (volume, centroid) = self.volume_and_centroid(cell, &own);
        let mut worst: f64 = 0.0;
        for &f in &own {
            let (fc, area) = self.face_centre_and_area(f);
            let d = match self.neighbour.get(f) {
                Some(&n) => sub(centre_of(n), centre_of(self.owner[f])),
                None => sub(fc, centroid),
            };
            let cos = dot(d, area) / (norm(d) * norm(area));
            if cos.is_finite() {
                worst = worst.max(cos.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
        Ok(CellFacts {
            centroid,
            volume: volume.abs(),
            max_non_orthogonality_deg: worst,
            faces: own,
        })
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
                return Err(ui_text::tr!(
                    "meshing.poly_topology.constant_polymesh_sets_names_cell_but",
                    set_name = set_name,
                    bad = bad,
                    n_cells = n_cells
                ));
            }
            let mut cells: Vec<usize> = ids;
            cells.sort_unstable();
            cells.dedup();
            Ok(cells)
        }
    }
}

/// MSH-03.2: the faces in the set `checkMesh` wrote for the face-set check `check`, when that set
/// holds only boundary faces; `Ok(false)` when it holds an internal face or no face. An error
/// names the missing or unreadable set file.
pub fn failed_faces_all_boundary(
    case_dir: &Path,
    topology: &PolyTopology,
    check: &QualityCheck,
) -> Result<bool, String> {
    let Some((set_name, SetKind::Face)) = quality_parser::set_for_check(&check.name) else {
        return Ok(false);
    };
    let path = case_dir
        .join("constant")
        .join("polyMesh")
        .join("sets")
        .join(set_name);
    let ids = foam_files::read_set(&path).map_err(|e| e.to_string())?;
    Ok(!ids.is_empty() && ids.iter().all(|&f| f >= topology.n_internal_faces()))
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
    let kind = set_kind_of_file(&path).ok_or_else(|| {
        ui_text::tr!(
            "meshing.poly_topology.constant_polymesh_sets_is_not_a",
            name = name
        )
    })?;
    let ids = foam_files::read_set(&path).map_err(|e| e.to_string())?;
    match kind {
        SetKind::Face => topology.cells_of_faces(&ids),
        SetKind::Cell => {
            let n_cells = topology.n_cells();
            if let Some(bad) = ids.iter().find(|&&c| c >= n_cells) {
                return Err(ui_text::tr!(
                    "meshing.poly_topology.constant_polymesh_sets_names_cell_but_2",
                    name = name,
                    bad = bad,
                    n_cells = n_cells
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
            "orion-poly-topology-{label}-{}",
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

    /// UIX-35: the split passes find the same faces and cell count as a plain scan, on a mesh
    /// large enough to be split across cores, for both the few-cell and the many-cell search.
    #[test]
    fn test_uix_35_split_face_search_matches_a_plain_scan() {
        let n = 100_000;
        let (points, faces, owner, neighbour) = fixtures::block_row_topology(n);
        let t = PolyTopology {
            points,
            faces,
            owner,
            neighbour,
        };
        assert_eq!(t.n_cells(), n);
        for cells in [
            vec![0],
            vec![n - 1, 7, 71, 50_000],
            (40_000..40_020).collect(),
        ] {
            let plain: Vec<usize> = (0..t.faces.len())
                .filter(|&f| {
                    cells.contains(&t.owner[f])
                        || t.neighbour.get(f).is_some_and(|c| cells.contains(c))
                })
                .collect();
            assert_eq!(t.faces_of_cells(&cells), plain, "{cells:?}");
        }
        assert!(t.cell_query(n).is_err());
    }

    /// UIX-35: a cell's centroid, volume and non-orthogonality on a row of unit cubes, and on
    /// a sheared copy where the known answers change.
    #[test]
    fn test_uix_35_cell_query_facts() {
        let dir = write_case("query", &fixtures::block_row_polymesh_files(6));
        let mut topology = PolyTopology::load(&dir).unwrap();
        let (centre, size) = topology.cell_center_and_size(2);
        let facts = topology.cell_query(2).unwrap();
        for (got, want) in facts.centroid.iter().zip(centre) {
            assert!((got - want).abs() < 1e-12, "{facts:?}");
        }
        let edge = size / 3f64.sqrt();
        assert!(
            (facts.volume - edge.powi(3)).abs() < 1e-9 * edge.powi(3),
            "{facts:?}"
        );
        assert!(facts.max_non_orthogonality_deg < 1e-6, "{facts:?}");
        assert_eq!(facts.faces.len(), 6);
        assert!(topology.cell_query(6).is_err());

        // Shear every point in x by 0.5 * y: volumes stay the same; faces between the cells
        // tilt, so the non-orthogonality becomes non-zero.
        for p in &mut topology.points {
            p[0] += 0.5 * p[1];
        }
        let sheared = topology.cell_query(2).unwrap();
        assert!((sheared.volume - facts.volume).abs() < 1e-9 * facts.volume);
        assert!(sheared.max_non_orthogonality_deg > 1.0, "{sheared:?}");
        let _ = std::fs::remove_dir_all(&dir);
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
