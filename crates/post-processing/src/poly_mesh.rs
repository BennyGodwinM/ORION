//! Reads `constant/polyMesh/{points,faces,owner,neighbour}` — OpenFOAM's own on-disk mesh
//! format, written in the project's `format ascii;` convention. Documented as a fixed,
//! recognized shape (FoamFile header, then a count, then a parenthesized list), not validated
//! against a real mesh this session — the same disclaimer `meshing::quality_parser` carries for
//! `checkMesh` output; real-mesh confirmation is the nightly/weekly validation gate's job.

use crate::compact_mesh::{CellAdjacency, CompactFaces, FaceChunk, FaceSet, Index, SparseFaces};
use crate::foam_files;
use crate::PostProcessingError;
use std::path::Path;

/// Strips `//` line comments (OpenFOAM's only comment form in these files).
pub(crate) fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|l| l.find("//").map(|i| &l[..i]).unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Finds the first list in `text` and returns its count and its items, one per line. Two forms:
///
/// - `<count>\n(\n...\n)` — the usual one, body lines kept as written. The FoamFile header's
///   dictionary uses `{`/`}`, never a bare `(` line, so the first digit-only line immediately
///   followed by a bare `(` line is always the list's own count, skipping the header.
/// - `<count>(a b c)` on one line — OpenFOAM writes a list of 10 or fewer plain values (labels,
///   scalars, vectors) this way, e.g. the 8 points of a one-cell mesh or a small field's
///   `internalField nonuniform List<scalar> 4(1 2 3 4);`. Its items are split at top-level
///   whitespace, so `(0 0 0) (1 0 0)` gives one vector per line.
///
/// Whichever form comes first in the text wins (a field's one-line `internalField` must not be
/// passed over for a multi-line `value` list further down in `boundaryField`).
pub(crate) fn find_count_and_list_body(text: &str) -> Option<(usize, String)> {
    let cleaned = strip_comments(text);
    let block = find_block_list(&cleaned);
    let inline = find_inline_list(&cleaned);
    match (block, inline) {
        (Some((at_b, b)), Some((at_i, i))) => Some(if at_i < at_b { i } else { b }),
        (Some((_, b)), None) => Some(b),
        (None, Some((_, i))) => Some(i),
        // A block that started but never closed (truncated write) also lands here.
        (None, None) => None,
    }
}

/// The `<count>\n(\n...\n)` form, with the byte offset of its count line; `None` when there
/// is none or it never closes (a truncated write).
fn find_block_list(cleaned: &str) -> Option<(usize, (usize, String))> {
    let mut offsets = Vec::new();
    let mut lines = Vec::new();
    let mut at = 0;
    for line in cleaned.split_inclusive('\n') {
        offsets.push(at);
        lines.push(line.trim());
        at += line.len();
    }
    for i in 0..lines.len() {
        let Ok(count) = lines[i].parse::<usize>() else {
            continue;
        };
        if i + 1 >= lines.len() || lines[i + 1] != "(" {
            continue;
        }
        let mut body = Vec::new();
        let mut j = i + 2;
        // A face of more than 10 points is a nested `(` ... `)` block of its own (`faces`).
        let mut depth = 0usize;
        while j < lines.len() && !(lines[j] == ")" && depth == 0) {
            match lines[j] {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ => {}
            }
            if !lines[j].is_empty() {
                body.push(lines[j]);
            }
            j += 1;
        }
        if j >= lines.len() {
            return None; // no closing ")" — an incomplete/truncated write.
        }
        return Some((offsets[i], (count, body.join("\n"))));
    }
    None
}

/// The `<count>(...)` form, with the byte offset of its count. The count must start a word and
/// be followed directly by `(`; the list must close on balanced parentheses (`None` if it never
/// does — a truncated write).
fn find_inline_list(cleaned: &str) -> Option<(usize, (usize, String))> {
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let word_start = i == 0 || bytes[i - 1].is_ascii_whitespace();
        if !(word_start && bytes[i].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let digits_end = i + bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
        if bytes.get(digits_end) != Some(&b'(') {
            i = digits_end;
            continue;
        }
        let count: usize = cleaned[i..digits_end].parse().ok()?;
        let mut depth = 0usize;
        let mut items = Vec::new();
        let mut item = String::new();
        for c in cleaned[digits_end..].chars() {
            match c {
                '(' => {
                    depth += 1;
                    if depth > 1 {
                        item.push(c);
                    }
                }
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        if !item.is_empty() {
                            items.push(std::mem::take(&mut item));
                        }
                        return Some((i, (count, items.join("\n"))));
                    }
                    item.push(c);
                }
                c if c.is_whitespace() && depth == 1 => {
                    if !item.is_empty() {
                        items.push(std::mem::take(&mut item));
                    }
                }
                c => item.push(c),
            }
        }
        return None; // unbalanced: truncated
    }
    None
}

pub fn parse_points(text: &str) -> Result<Vec<[f64; 3]>, PostProcessingError> {
    let (count, body) = find_count_and_list_body(text).ok_or(PostProcessingError::Incomplete)?;
    let mut points = Vec::new();
    for line in body.lines() {
        let inner = line.trim().trim_start_matches('(').trim_end_matches(')');
        let coords: Vec<f64> = inner
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if coords.len() != 3 {
            return Err(PostProcessingError::Incomplete);
        }
        points.push([coords[0], coords[1], coords[2]]);
    }
    if points.len() != count {
        return Err(PostProcessingError::Incomplete);
    }
    Ok(points)
}

/// Each face entry is `N(i0 i1 ... iN-1)` — the point-index list for that face.
pub fn parse_faces(text: &str) -> Result<Vec<Vec<usize>>, PostProcessingError> {
    let (count, body) = find_count_and_list_body(text).ok_or(PostProcessingError::Incomplete)?;
    // `n(a b c)` on one line, or, for a face of more than 10 points, `n`, `(`, one label a
    // line, `)`: read as a stream of numbers and parentheses, not line by line.
    let mut faces = Vec::new();
    let mut tokens = body
        .replace('(', " ( ")
        .replace(')', " ) ")
        .split_whitespace()
        .map(str::to_string)
        .collect::<Vec<_>>()
        .into_iter();
    while let Some(n) = tokens.next() {
        let n: usize = n.parse().map_err(|_| PostProcessingError::Incomplete)?;
        if tokens.next().as_deref() != Some("(") {
            return Err(PostProcessingError::Incomplete);
        }
        let mut indices = Vec::with_capacity(n);
        loop {
            match tokens.next().as_deref() {
                Some(")") => break,
                Some(v) => indices.push(v.parse().map_err(|_| PostProcessingError::Incomplete)?),
                None => return Err(PostProcessingError::Incomplete),
            }
        }
        if indices.is_empty() || indices.len() != n {
            return Err(PostProcessingError::Incomplete);
        }
        faces.push(indices);
    }
    if faces.len() != count {
        return Err(PostProcessingError::Incomplete);
    }
    Ok(faces)
}

/// `owner` and `neighbour` share the same shape: one cell index per line.
pub fn parse_owner_or_neighbour(text: &str) -> Result<Vec<usize>, PostProcessingError> {
    let (count, body) = find_count_and_list_body(text).ok_or(PostProcessingError::Incomplete)?;
    let mut values = Vec::new();
    for line in body.lines() {
        let v: usize = line
            .trim()
            .parse()
            .map_err(|_| PostProcessingError::Incomplete)?;
        values.push(v);
    }
    if values.len() != count {
        return Err(PostProcessingError::Incomplete);
    }
    Ok(values)
}

/// A wall-boundary face, carried for the derived wall-shear-stress and y+ fields
/// (TOR-05-qfryvEN). `normal` is a unit outward normal computed from the face's own vertices
/// (Newell's method); `distance` is the owner cell center's distance from the face along that
/// normal. `centre` is the face's vertex-average centre, so a readout can name the wall face
/// nearest a picked point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallFace {
    pub owner_cell: usize,
    pub normal: [f64; 3],
    pub distance: f64,
    pub centre: [f64; 3],
    /// PST-04: the face's area, m² (half the length of its Newell vector).
    pub area: f64,
}

/// One boundary face (every face past the internal ones — `faces[neighbour.len()..]`), kept
/// so Post-Processing's 3D viewport can draw the case's own outer surface coloured by its
/// owner cell's field value (TOR-05-jOrfkkV).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoundaryFace {
    /// Indices into `PolyMesh::points`.
    pub vertices: Vec<usize>,
    pub owner_cell: usize,
}

/// ADV-04: one patch's run of boundary faces — `first..first + count` index
/// `PolyMesh::boundary_faces` (which hold the faces past the internal ones, in face order).
#[derive(Clone, Debug, PartialEq)]
pub struct PatchFaces {
    pub name: String,
    pub patch_type: String,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PolyMesh {
    /// The mesh's vertices, as `constant/polyMesh/points` lists them (all finite — a NaN or
    /// infinite coordinate is rejected at load).
    pub points: Vec<[f64; 3]>,
    /// Every boundary face, in face order.
    pub boundary_faces: Vec<BoundaryFace>,
    /// ADV-04: where each patch's faces lie in `boundary_faces`, in the boundary file's order;
    /// empty when the case has no `constant/polyMesh/boundary` file.
    pub patches: Vec<PatchFaces>,
    pub cell_centers: Vec<[f64; 3]>,
    /// Cell-adjacency built from `owner`/`neighbour` across internal faces only — the
    /// connectivity the derived gradient-based fields (vorticity, Q-criterion) walk. See this
    /// epic's Key Decisions for the divided-difference gradient this feeds.
    pub cell_neighbours: CellAdjacency,
    /// Keyed by patch name — empty when the case has no `constant/polyMesh/boundary` file, or
    /// no patch declares `type wall;`.
    pub wall_faces: std::collections::BTreeMap<String, Vec<WallFace>>,
    /// PST-07: each wall face's OpenFOAM `y` and `delta` (`y_plus::wall_geometry`), keyed and
    /// ordered as `wall_faces`.
    pub wall_geometry: std::collections::BTreeMap<String, Vec<crate::y_plus::WallGeometry>>,
}

/// A cell's center is approximated as the average of the centers of every face that touches it
/// — `owner` names every face's owning cell; `neighbour` (shorter — only internal faces have
/// one) names the second cell an internal face also touches. A documented simplification of the
/// true volume-weighted centroid.
pub fn compute_cell_centers(
    points: &[[f64; 3]],
    faces: &CompactFaces,
    owner: &[u32],
    neighbour: &[u32],
) -> Vec<[f64; 3]> {
    let cell_count = cell_count_of(owner, neighbour);
    let mut sums = vec![[0.0_f64; 3]; cell_count];
    let mut counts = vec![0u32; cell_count];

    let face_center = |face: &[u32]| -> [f64; 3] {
        let mut sum = [0.0_f64; 3];
        for &idx in face {
            let p = points[idx as usize];
            sum[0] += p[0];
            sum[1] += p[1];
            sum[2] += p[2];
        }
        let n = face.len() as f64;
        [sum[0] / n, sum[1] / n, sum[2] / n]
    };

    let mut add = |cell: u32, center: [f64; 3]| {
        let cell = cell as usize;
        sums[cell][0] += center[0];
        sums[cell][1] += center[1];
        sums[cell][2] += center[2];
        counts[cell] += 1;
    };

    for (face_idx, face) in faces.iter().enumerate() {
        let center = face_center(face);
        add(owner[face_idx], center);
        if face_idx < neighbour.len() {
            add(neighbour[face_idx], center);
        }
    }

    (0..cell_count)
        .map(|i| {
            let n = counts[i].max(1) as f64;
            [sums[i][0] / n, sums[i][1] / n, sums[i][2] / n]
        })
        .collect()
}

/// `owner`/`neighbour` restricted to internal faces (the first `neighbour.len()` faces) give
/// each cell its touching-cell adjacency — the connectivity the divided-difference gradient
/// (this epic's Key Decisions) walks.
pub fn compute_cell_neighbours(owner: &[u32], neighbour: &[u32]) -> CellAdjacency {
    CellAdjacency::from_faces(owner, neighbour, cell_count_of(owner, neighbour))
}

/// One more than the highest cell index `owner` or `neighbour` names.
fn cell_count_of(owner: &[u32], neighbour: &[u32]) -> usize {
    owner
        .iter()
        .chain(neighbour.iter())
        .max()
        .map_or(0, |&m| m as usize + 1)
}

/// An out-of-range vertex index is a malformed `faces`/`points` pair — `Incomplete`, never a
/// silently partial average (the same error load_poly_mesh's own `validate_mesh_lists`/`FacePass`
/// already rejects this against before either of these is called; this is strictly belt and
/// braces, since a caller may one day reach it without going through that validation first).
pub(crate) fn face_center<I: Index>(
    points: &[[f64; 3]],
    face: &[I],
) -> Result<[f64; 3], PostProcessingError> {
    if face.is_empty() {
        return Err(PostProcessingError::Incomplete);
    }
    let mut sum = [0.0_f64; 3];
    for &idx in face {
        let p = points
            .get(idx.ix())
            .ok_or(PostProcessingError::Incomplete)?;
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    let n = face.len() as f64;
    Ok([sum[0] / n, sum[1] / n, sum[2] / n])
}

/// Newell's method — a robust unit normal for a planar polygon face, used only for its
/// direction (orientation is not otherwise significant to the wall-shear magnitude this feeds).
/// An out-of-range vertex index is `Incomplete`, for the same reason as `face_center`.
pub(crate) fn face_normal<I: Index>(
    points: &[[f64; 3]],
    face: &[I],
) -> Result<[f64; 3], PostProcessingError> {
    let n = newell_vector(points, face)?;
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    Ok(if len > 0.0 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0, 0.0, 0.0]
    })
}

/// PST-04: a polygon's area, m² — half the length of its Newell vector (exact for a planar
/// face).
pub(crate) fn face_area<I: Index>(
    points: &[[f64; 3]],
    face: &[I],
) -> Result<f64, PostProcessingError> {
    let n = newell_vector(points, face)?;
    Ok(0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt())
}

/// Newell's sum over a polygon's edges: normal to the face, twice its area long.
fn newell_vector<I: Index>(
    points: &[[f64; 3]],
    face: &[I],
) -> Result<[f64; 3], PostProcessingError> {
    if face.is_empty() {
        return Err(PostProcessingError::Incomplete);
    }
    let mut n = [0.0_f64; 3];
    let m = face.len();
    for i in 0..m {
        let p0 = points
            .get(face[i].ix())
            .ok_or(PostProcessingError::Incomplete)?;
        let p1 = points
            .get(face[(i + 1) % m].ix())
            .ok_or(PostProcessingError::Incomplete)?;
        n[0] += (p0[1] - p1[1]) * (p0[2] + p1[2]);
        n[1] += (p0[2] - p1[2]) * (p0[0] + p1[0]);
        n[2] += (p0[0] - p1[0]) * (p0[1] + p1[1]);
    }
    Ok(n)
}

/// One `constant/polyMesh/boundary` patch entry — `name { type …; nFaces …; startFace …; }`.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundaryPatchDef {
    pub name: String,
    pub patch_type: String,
    pub n_faces: usize,
    pub start_face: usize,
}

/// Parses `constant/polyMesh/boundary`: a count, then that many
/// `name { type …; nFaces …; startFace …; }` blocks.
pub fn parse_boundary(text: &str) -> Result<Vec<BoundaryPatchDef>, PostProcessingError> {
    let (count, body) = find_count_and_list_body(text).ok_or(PostProcessingError::Incomplete)?;
    let mut patches = Vec::new();
    let mut lines = body.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        let name = line.to_string();
        let mut patch_type = None;
        let mut n_faces = None;
        let mut start_face = None;
        while let Some(&inner) = lines.peek() {
            if inner == "{" {
                lines.next();
                continue;
            }
            if inner == "}" {
                lines.next();
                break;
            }
            let entry = lines.next().unwrap().trim_end_matches(';');
            if let Some(v) = entry.strip_prefix("type") {
                patch_type = Some(v.trim().to_string());
            } else if let Some(v) = entry.strip_prefix("nFaces") {
                n_faces = v.trim().parse().ok();
            } else if let Some(v) = entry.strip_prefix("startFace") {
                start_face = v.trim().parse().ok();
            }
        }
        patches.push(BoundaryPatchDef {
            name,
            patch_type: patch_type.ok_or(PostProcessingError::Incomplete)?,
            n_faces: n_faces.ok_or(PostProcessingError::Incomplete)?,
            start_face: start_face.ok_or(PostProcessingError::Incomplete)?,
        });
    }
    if patches.len() != count {
        return Err(PostProcessingError::Incomplete);
    }
    Ok(patches)
}

/// Every `type wall;` patch's faces, as `WallFace`s keyed by patch name. A malformed
/// `startFace`/`nFaces` range (overflowing, or indexing past `faces`/`owner`) or a malformed
/// face/vertex within that range is `Incomplete`, never silently skipped — the same case
/// `load_poly_mesh`'s own `validate_mesh_consistency`/`validate_boundary_consistency` already
/// reject before this runs; this is strictly belt and braces for a caller that reaches it
/// without going through that validation first.
pub fn build_wall_faces<F: FaceSet>(
    points: &[[f64; 3]],
    faces: &F,
    owner: &[u32],
    cell_centers: &[[f64; 3]],
    boundary: &[BoundaryPatchDef],
) -> Result<std::collections::BTreeMap<String, Vec<WallFace>>, PostProcessingError> {
    let mut wall_faces: std::collections::BTreeMap<String, Vec<WallFace>> =
        std::collections::BTreeMap::new();
    for patch in boundary {
        if patch.patch_type != "wall" {
            continue;
        }
        let mut entries = Vec::new();
        let face_range_end = patch
            .start_face
            .checked_add(patch.n_faces)
            .ok_or(PostProcessingError::Incomplete)?;
        let face_range = patch.start_face..face_range_end;
        for (face_idx, &owner_cell) in owner
            .iter()
            .enumerate()
            .take(face_range.end)
            .skip(face_range.start)
        {
            let face = faces
                .face(face_idx)
                .ok_or(PostProcessingError::Incomplete)?;
            let owner_cell = owner_cell as usize;
            let cc = cell_centers
                .get(owner_cell)
                .ok_or(PostProcessingError::Incomplete)?;
            let normal = face_normal(points, face)?;
            let fc = face_center(points, face)?;
            let d = [cc[0] - fc[0], cc[1] - fc[1], cc[2] - fc[2]];
            let distance = (d[0] * normal[0] + d[1] * normal[1] + d[2] * normal[2]).abs();
            entries.push(WallFace {
                owner_cell,
                normal,
                distance,
                centre: fc,
                area: face_area(points, face)?,
            });
        }
        wall_faces.insert(patch.name.clone(), entries);
    }
    Ok(wall_faces)
}

/// A malformed or still-being-written mesh (an out-of-range vertex/owner index, a count
/// mismatch, or a boundary face range past the end of `faces`) is `Incomplete`, the same error
/// TOR-05-NdYX1ws already covers for a partial time-directory write — never silently dropped or
/// clamped. `load_poly_mesh` checks the lists it holds before building anything downstream from
/// the raw indices (this function), and every face as the faces file streams past
/// (`FacePass::take`), so the screen's Error state (with Retry) is what the user sees, not a
/// quietly wrong or partial derived field.
fn validate_mesh_lists(
    points: &[[f64; 3]],
    owner: &[u32],
    neighbour: &[u32],
) -> Result<(), PostProcessingError> {
    if neighbour.len() > owner.len() {
        return Err(PostProcessingError::Incomplete); // internal faces can't outnumber all faces.
    }
    // A NaN/infinite coordinate (`"nan"` parses as an `f64`) would poison every cell centre,
    // nearest-cell lookup, and camera fit downstream — rejected here instead.
    if points.iter().flatten().any(|c| !c.is_finite()) {
        return Err(PostProcessingError::Incomplete);
    }
    // Every cell owns at least one face, so a valid cell index is always below the face count
    // (`owner.len()`, which the faces file must then match). Bounding it here keeps
    // `compute_cell_centers`/`compute_cell_neighbours` from sizing their per-cell buffers (or
    // overflowing `max + 1`) from a hostile or corrupt `owner`/`neighbour`.
    if owner
        .iter()
        .chain(neighbour.iter())
        .any(|&cell| cell as usize >= owner.len())
    {
        return Err(PostProcessingError::Incomplete);
    }
    Ok(())
}

fn validate_boundary_consistency(
    boundary: &[BoundaryPatchDef],
    face_count: usize,
) -> Result<(), PostProcessingError> {
    for patch in boundary {
        let Some(end) = patch.start_face.checked_add(patch.n_faces) else {
            return Err(PostProcessingError::Incomplete);
        };
        if end > face_count {
            return Err(PostProcessingError::Incomplete);
        }
    }
    Ok(())
}

/// The sums that become the cell centres: each cell's face centres added up, and how many.
/// Held as the one array the centres are then divided into place in (PST-16: no second
/// 24-bytes-a-cell array while a mesh of millions of cells loads).
struct CentreSums {
    sums: Vec<[f64; 3]>,
    counts: Vec<u32>,
}

impl CentreSums {
    fn new(cells: usize) -> Self {
        Self {
            sums: vec![[0.0; 3]; cells],
            counts: vec![0; cells],
        }
    }

    fn add(&mut self, cell: u32, centre: [f64; 3]) {
        let cell = cell as usize;
        let sum = &mut self.sums[cell];
        sum[0] += centre[0];
        sum[1] += centre[1];
        sum[2] += centre[2];
        self.counts[cell] += 1;
    }

    fn into_centres(self) -> Vec<[f64; 3]> {
        let Self {
            mut sums, counts, ..
        } = self;
        for (sum, &count) in sums.iter_mut().zip(&counts) {
            let n = f64::from(count.max(1));
            *sum = [sum[0] / n, sum[1] / n, sum[2] / n];
        }
        sums
    }
}

/// PST-16: what one pass over the `faces` file takes from it, so the whole list is never held:
/// each face is checked, its centre added to the cells either side of it, the boundary faces
/// kept for the viewport, and the faces the wall computations need kept for them.
struct FacePass<'a> {
    points: &'a [[f64; 3]],
    owner: &'a [u32],
    neighbour: &'a [u32],
    wanted: &'a [u32],
    centres: CentreSums,
    boundary_faces: Vec<BoundaryFace>,
    wall_faces: SparseFaces,
    /// Set when `take` found a face the other mesh files do not agree with.
    inconsistent: bool,
}

impl FacePass<'_> {
    /// `Incomplete` when a face has fewer than three points, names a point the mesh does not
    /// have, or has no owner.
    fn take(&mut self, chunk: FaceChunk<'_>) -> Result<(), foam_files::FileProblem> {
        let result = self.take_faces(chunk);
        self.inconsistent |= result.is_err();
        result
    }

    fn take_faces(&mut self, chunk: FaceChunk<'_>) -> Result<(), foam_files::FileProblem> {
        let inconsistent = || {
            foam_files::FileProblem::new(
                foam_files::FileErrorKind::Damaged,
                "the points, faces, owner and neighbour files do not agree. A face names a point \
                 that does not exist, or an owner list does not match the faces",
            )
        };
        for (index, face) in chunk.iter() {
            if face.len() < 3 || face.iter().any(|&p| p as usize >= self.points.len()) {
                return Err(inconsistent());
            }
            let owner = *self.owner.get(index).ok_or_else(inconsistent)?;
            let centre = face_center(self.points, face).map_err(|_| inconsistent())?;
            self.centres.add(owner, centre);
            if let Some(&neighbour) = self.neighbour.get(index) {
                self.centres.add(neighbour, centre);
            } else {
                self.boundary_faces.push(BoundaryFace {
                    vertices: face.iter().map(|&p| p as usize).collect(),
                    owner_cell: owner as usize,
                });
            }
        }
        self.wall_faces.offer(self.wanted, &chunk);
        Ok(())
    }
}

pub fn load_poly_mesh(case_dir: &Path) -> Result<PolyMesh, PostProcessingError> {
    let dir = case_dir.join("constant").join("polyMesh");
    // Issue #153: the format-aware readers (ascii and binary), shared with the meshing crate.
    // The three files are independent, so they are read side by side (PST-16: the open time).
    let (points, owner, neighbour) = std::thread::scope(|scope| {
        let points = scope.spawn(|| foam_files::read_points(&dir.join("points")));
        let owner = scope.spawn(|| foam_files::read_labels_u32(&dir.join("owner")));
        let neighbour = foam_files::read_labels_u32(&dir.join("neighbour"));
        (points.join(), owner.join(), neighbour)
    });
    // A panic in a reader is a bug, not a file problem: it is propagated, not reworded.
    let points = points.unwrap_or_else(|p| std::panic::resume_unwind(p))?;
    let owner = owner.unwrap_or_else(|p| std::panic::resume_unwind(p))?;
    let neighbour = neighbour?;
    let damaged_mesh = |_| {
        foam_files::FileProblem::new(
            foam_files::FileErrorKind::Damaged,
            "the points, faces, owner and neighbour files do not agree. A face names a point \
             that does not exist, or an owner list does not match the faces",
        )
        .for_file(&dir)
    };
    validate_mesh_lists(&points, &owner, &neighbour).map_err(damaged_mesh)?;

    let boundary_path = dir.join("boundary");
    let boundary = if boundary_path.exists() {
        let damaged = |_| {
            foam_files::FileProblem::new(
                foam_files::FileErrorKind::Damaged,
                "a patch entry is missing, or names faces the mesh does not have",
            )
            .for_file(&boundary_path)
        };
        let boundary =
            parse_boundary(&foam_files::read_checked_text(&boundary_path)?).map_err(damaged)?;
        validate_boundary_consistency(&boundary, owner.len()).map_err(damaged)?;
        boundary
    } else {
        Vec::new()
    };

    // PST-16: one pass over the faces file, in runs, instead of holding every face.
    let wanted = crate::y_plus::wall_faces_needed(&owner, &neighbour, &boundary);
    let mut pass = FacePass {
        points: &points,
        owner: &owner,
        neighbour: &neighbour,
        wanted: &wanted,
        centres: CentreSums::new(cell_count_of(&owner, &neighbour)),
        boundary_faces: Vec::new(),
        wall_faces: SparseFaces::with_capacity(wanted.len()),
        inconsistent: false,
    };
    let streamed = foam_files::stream_faces(&dir.join("faces"), |chunk| pass.take(chunk));
    // A face that disagrees with the other files is a mesh problem, named at the mesh folder.
    if pass.inconsistent {
        return Err(damaged_mesh(PostProcessingError::Incomplete).into());
    }
    let face_count = streamed?;
    if face_count != owner.len() {
        return Err(damaged_mesh(PostProcessingError::Incomplete).into());
    }
    let FacePass {
        centres,
        boundary_faces,
        wall_faces: sparse_walls,
        ..
    } = pass;
    drop(wanted);
    let cell_centers = centres.into_centres();
    let (wall_faces, wall_geometry) = if boundary.is_empty() {
        Default::default()
    } else {
        let damaged = |_| {
            foam_files::FileProblem::new(
                foam_files::FileErrorKind::Damaged,
                "a patch entry is missing, or names faces the mesh does not have",
            )
            .for_file(&boundary_path)
        };
        let walls = build_wall_faces(&points, &sparse_walls, &owner, &cell_centers, &boundary)
            .map_err(damaged)?;
        let geometry =
            crate::y_plus::wall_geometry(&points, &sparse_walls, &owner, &neighbour, &boundary);
        (walls, geometry)
    };
    let cell_neighbours = compute_cell_neighbours(&owner, &neighbour);
    let n_internal = neighbour.len();
    let patches = boundary
        .iter()
        .filter(|p| p.start_face >= n_internal)
        .map(|p| PatchFaces {
            name: p.name.clone(),
            patch_type: p.patch_type.clone(),
            first: p.start_face - n_internal,
            count: p.n_faces,
        })
        .filter(|p| p.first + p.count <= boundary_faces.len())
        .collect();

    Ok(PolyMesh {
        points,
        boundary_faces,
        patches,
        cell_centers,
        cell_neighbours,
        wall_faces,
        wall_geometry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS_FIXTURE: &str = "\
FoamFile
{
    version     2.0;
    format      ascii;
    class       vectorField;
    object      points;
}

4
(
(0 0 0)
(1 0 0)
(1 1 0)
(0 1 0)
)
";

    #[test]
    fn test_parse_points_reads_a_small_fixture() {
        let points = parse_points(POINTS_FIXTURE).unwrap();
        assert_eq!(points.len(), 4);
        assert_eq!(points[0], [0.0, 0.0, 0.0]);
        assert_eq!(points[2], [1.0, 1.0, 0.0]);
    }

    const FACES_FIXTURE: &str = "\
FoamFile
{
    format ascii;
    class faceList;
    object faces;
}

2
(
4(0 1 2 3)
3(0 1 2)
)
";

    #[test]
    fn test_parse_faces_reads_mixed_face_sizes() {
        let faces = parse_faces(FACES_FIXTURE).unwrap();
        assert_eq!(faces.len(), 2);
        assert_eq!(faces[0], vec![0, 1, 2, 3]);
        assert_eq!(faces[1], vec![0, 1, 2]);
    }

    /// A toy 2-cell fixture: cell 0 touches faces at z=1 (shared, internal) and z=0; cell 1
    /// touches the shared face and z=2. Each face is a unit square, so its center is easy to
    /// verify by hand, and so is the resulting per-cell average.
    #[test]
    fn test_cell_centers_average_every_touching_face_for_a_two_cell_fixture() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 2.0],
            [1.0, 0.0, 2.0],
            [1.0, 1.0, 2.0],
            [0.0, 1.0, 2.0],
        ];
        // Face 0 (internal, z=1), face 1 (boundary, z=0), face 2 (boundary, z=2).
        let faces = vec![vec![4, 5, 6, 7], vec![0, 1, 2, 3], vec![8, 9, 10, 11]];
        let owner = vec![0, 0, 1];
        let neighbour = vec![1]; // only face 0 is internal.

        let centers = compute_cell_centers(
            &points,
            &CompactFaces::from_small(&faces),
            &owner,
            &neighbour,
        );
        assert_eq!(centers.len(), 2);
        assert_eq!(centers[0], [0.5, 0.5, 0.5]);
        assert_eq!(centers[1], [0.5, 0.5, 1.5]);
    }

    #[test]
    fn test_single_line_lists_parse() {
        // A one-cell blockMesh writes its 8 points on one line.
        let points = parse_points(
            "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class vectorField;\n}\n\n8((0 0 0) (1 0 0) (1 1 0) (0 1 0) (0 0 1) (1 0 1) (1 1 1) (0 1 1))\n",
        )
        .expect("one-line points");
        assert_eq!(points.len(), 8);
        assert_eq!(points[6], [1.0, 1.0, 1.0]);
        // A truncated one-line list is still incomplete.
        assert!(parse_points("8((0 0 0) (1 0 0)").is_err());
    }

    #[test]
    fn test_find_count_and_list_body_returns_none_on_truncated_file() {
        let truncated = "4\n(\n(0 0 0)\n(1 0 0)\n"; // never closes with ")"
        assert!(find_count_and_list_body(truncated).is_none());
    }

    #[test]
    fn test_compute_cell_neighbours_only_links_cells_across_internal_faces() {
        // Same 2-cell fixture as the cell-center test above: face 0 is internal, faces 1/2 are
        // boundary — only face 0 should produce an adjacency link.
        let owner = vec![0, 0, 1];
        let neighbour = vec![1]; // only face 0 is internal.
        let adjacency = compute_cell_neighbours(&owner, &neighbour);
        assert_eq!(adjacency.len(), 2);
        assert_eq!(adjacency[0], vec![1]);
        assert_eq!(adjacency[1], vec![0]);
    }

    const BOUNDARY_FIXTURE: &str = "\
FoamFile
{
    format ascii;
    class polyBoundaryMesh;
    object boundary;
}

2
(
    inlet
    {
        type patch;
        nFaces 1;
        startFace 0;
    }
    walls
    {
        type wall;
        nFaces 2;
        startFace 1;
    }
)
";

    #[test]
    fn test_parse_boundary_reads_patch_type_nfaces_and_startface() {
        let patches = parse_boundary(BOUNDARY_FIXTURE).unwrap();
        assert_eq!(patches.len(), 2);
        assert_eq!(patches[0].name, "inlet");
        assert_eq!(patches[0].patch_type, "patch");
        assert_eq!(patches[0].n_faces, 1);
        assert_eq!(patches[0].start_face, 0);
        assert_eq!(patches[1].name, "walls");
        assert_eq!(patches[1].patch_type, "wall");
        assert_eq!(patches[1].n_faces, 2);
        assert_eq!(patches[1].start_face, 1);
    }

    #[test]
    fn test_build_wall_faces_only_keeps_type_wall_patches() {
        // A unit cube: owner cell 0 touches a bottom face (z=0) that is the sole "walls" patch
        // face. The owner cell center (0.5,0.5,0.5) is distance 0.5 from that face along z.
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let faces = vec![vec![0, 1, 2, 3]];
        let owner = vec![0u32];
        let cell_centers = vec![[0.5, 0.5, 0.5]];
        let boundary = vec![
            BoundaryPatchDef {
                name: "inlet".to_string(),
                patch_type: "patch".to_string(),
                n_faces: 0,
                start_face: 0,
            },
            BoundaryPatchDef {
                name: "walls".to_string(),
                patch_type: "wall".to_string(),
                n_faces: 1,
                start_face: 0,
            },
        ];
        let wall_faces = build_wall_faces(
            &points,
            &CompactFaces::from_small(&faces),
            &owner,
            &cell_centers,
            &boundary,
        )
        .unwrap();
        assert!(!wall_faces.contains_key("inlet"));
        let walls = wall_faces.get("walls").unwrap();
        assert_eq!(walls.len(), 1);
        assert_eq!(walls[0].owner_cell, 0);
        assert!((walls[0].distance - 0.5).abs() < 1e-9);
        assert!((walls[0].normal[2].abs() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn test_face_center_rejects_an_out_of_range_vertex_index() {
        let points = vec![[0.0, 0.0, 0.0]];
        assert_eq!(
            face_center(&points, &[0usize, 5]),
            Err(PostProcessingError::Incomplete)
        );
    }

    #[test]
    fn test_face_normal_rejects_an_out_of_range_vertex_index() {
        let points = vec![[0.0, 0.0, 0.0]];
        assert_eq!(
            face_normal(&points, &[0usize, 5]),
            Err(PostProcessingError::Incomplete)
        );
    }

    /// `build_wall_faces` itself (not just `load_poly_mesh`'s validation ahead of it) rejects a
    /// wall patch whose face range runs past the end of `faces` — belt and braces for a caller
    /// that reaches it without going through `validate_boundary_consistency` first.
    #[test]
    fn test_build_wall_faces_rejects_a_face_index_past_the_end_of_faces() {
        let points = vec![[0.0, 0.0, 0.0]];
        let faces: Vec<Vec<usize>> = vec![]; // no faces at all.
        let owner = vec![0u32]; // but `owner` claims one exists.
        let cell_centers = vec![[0.0, 0.0, 0.0]];
        let boundary = vec![BoundaryPatchDef {
            name: "walls".to_string(),
            patch_type: "wall".to_string(),
            n_faces: 1,
            start_face: 0,
        }];
        assert_eq!(
            build_wall_faces(
                &points,
                &CompactFaces::from_small(&faces),
                &owner,
                &cell_centers,
                &boundary
            ),
            Err(PostProcessingError::Incomplete)
        );
    }

    // --- Malformed-mesh validation (reviewer follow-up): an out-of-range index is the mesh
    // being malformed or still being written — TOR-05-NdYX1ws's `Incomplete`, surfaced to the
    // user as the screen's Error state with Retry, never silently dropped or clamped. ---

    fn unique_mesh_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-poly-mesh-validation-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    /// What `load_poly_mesh` checks of a mesh: the lists it holds, then every face as the
    /// faces file streams past, then that there is one owner a face.
    fn validate_mesh_consistency(
        points: &[[f64; 3]],
        faces: &CompactFaces,
        owner: &[u32],
        neighbour: &[u32],
    ) -> Result<(), PostProcessingError> {
        validate_mesh_lists(points, owner, neighbour)?;
        let mut pass = FacePass {
            points,
            owner,
            neighbour,
            wanted: &[],
            centres: CentreSums::new(cell_count_of(owner, neighbour)),
            boundary_faces: Vec::new(),
            wall_faces: SparseFaces::with_capacity(0),
            inconsistent: false,
        };
        pass.take(faces.as_chunk())
            .map_err(|_| PostProcessingError::Incomplete)?;
        if faces.len() != owner.len() {
            return Err(PostProcessingError::Incomplete);
        }
        Ok(())
    }

    #[test]
    fn test_validate_mesh_consistency_rejects_an_owner_count_that_does_not_match_faces() {
        let points = vec![[0.0, 0.0, 0.0]];
        let faces: Vec<Vec<usize>> = vec![vec![0, 0, 0, 0]];
        let owner: Vec<u32> = vec![]; // one face, but no owner for it.
        let neighbour: Vec<u32> = vec![];
        assert_eq!(
            validate_mesh_consistency(
                &points,
                &CompactFaces::from_small(&faces),
                &owner,
                &neighbour
            ),
            Err(PostProcessingError::Incomplete)
        );
    }

    #[test]
    fn test_validate_mesh_consistency_rejects_an_out_of_range_vertex_index() {
        let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        // Index 5 does not exist in `points` — a malformed or truncated `faces` file.
        let faces: Vec<Vec<usize>> = vec![vec![0, 1, 5, 0]];
        let owner = vec![0u32];
        let neighbour: Vec<u32> = vec![];
        assert_eq!(
            validate_mesh_consistency(
                &points,
                &CompactFaces::from_small(&faces),
                &owner,
                &neighbour
            ),
            Err(PostProcessingError::Incomplete)
        );
    }

    #[test]
    fn test_validate_mesh_consistency_rejects_a_face_with_fewer_than_three_points() {
        let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for face in [vec![], vec![0, 1]] {
            assert_eq!(
                validate_mesh_consistency(&points, &CompactFaces::from_small(&[face]), &[0], &[]),
                Err(PostProcessingError::Incomplete)
            );
        }
    }

    #[test]
    fn test_validate_mesh_consistency_rejects_a_cell_index_at_or_above_the_face_count() {
        let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let faces: Vec<Vec<usize>> = vec![vec![0, 1, 1, 0]];
        // A hostile `owner` value would otherwise overflow `max + 1` or size a huge buffer.
        for bad_cell in [1u32, u32::MAX] {
            assert_eq!(
                validate_mesh_consistency(
                    &points,
                    &CompactFaces::from_small(&faces),
                    &[bad_cell],
                    &[]
                ),
                Err(PostProcessingError::Incomplete)
            );
        }
    }

    #[test]
    fn test_validate_mesh_consistency_accepts_the_two_cell_fixture() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 2.0],
            [1.0, 0.0, 2.0],
            [1.0, 1.0, 2.0],
            [0.0, 1.0, 2.0],
        ];
        let faces = vec![vec![4, 5, 6, 7], vec![0, 1, 2, 3], vec![8, 9, 10, 11]];
        let owner = vec![0, 0, 1];
        let neighbour = vec![1];
        assert_eq!(
            validate_mesh_consistency(
                &points,
                &CompactFaces::from_small(&faces),
                &owner,
                &neighbour
            ),
            Ok(())
        );
    }

    #[test]
    fn test_validate_boundary_consistency_rejects_a_range_past_the_end_of_faces() {
        let boundary = vec![BoundaryPatchDef {
            name: "walls".to_string(),
            patch_type: "wall".to_string(),
            n_faces: 5,
            start_face: 2,
        }];
        // Only 4 faces exist in total — this patch's range (2..7) runs past the end.
        assert_eq!(
            validate_boundary_consistency(&boundary, 4),
            Err(PostProcessingError::Incomplete)
        );
    }

    #[test]
    fn test_validate_boundary_consistency_rejects_start_face_plus_n_faces_overflow() {
        let boundary = vec![BoundaryPatchDef {
            name: "walls".to_string(),
            patch_type: "wall".to_string(),
            n_faces: usize::MAX,
            start_face: 1,
        }];
        assert_eq!(
            validate_boundary_consistency(&boundary, 4),
            Err(PostProcessingError::Incomplete)
        );
    }

    /// End to end: `load_poly_mesh` on a case whose `owner` file is truncated relative to
    /// `faces` reports `Incomplete`, so the Post-Processing screen shows its Error state with
    /// Retry (TOR-05-NdYX1ws) instead of building wrong or partial derived fields from it.
    #[test]
    fn test_load_poly_mesh_reports_incomplete_for_a_malformed_owner_file() {
        let case_dir = unique_mesh_dir("malformed-owner");
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        // Every real OpenFOAM mesh file starts with a `FoamFile` header.
        let header = "FoamFile\n{\n    format ascii;\n    class dictionary;\n    object x;\n}\n";
        std::fs::write(
            dir.join("points"),
            format!("{header}4\n(\n(0 0 0)\n(1 0 0)\n(1 1 0)\n(0 1 0)\n)\n"),
        )
        .unwrap();
        // 2 faces, but `owner` (parses cleanly — its own count matches its own body) has only
        // 1 entry — a case still being written, not a truncated-list parse failure.
        std::fs::write(
            dir.join("faces"),
            format!("{header}2\n(\n4(0 1 2 3)\n4(0 1 2 3)\n)\n"),
        )
        .unwrap();
        std::fs::write(dir.join("owner"), format!("{header}1\n(\n0\n)\n")).unwrap();
        std::fs::write(dir.join("neighbour"), format!("{header}0\n(\n)\n")).unwrap();

        let result = load_poly_mesh(&case_dir);
        match result {
            Err(PostProcessingError::File(e)) => {
                assert_eq!(e.kind, foam_files::FileErrorKind::Damaged);
                assert_eq!(e.file, "constant/polyMesh");
            }
            other => panic!("a named mesh error, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// An n x n x n unit hexahedral mesh in OpenFOAM's face order: the internal faces cell by
    /// cell, then the six sides (x-, x+, y-, y+, z-, z+), each as one patch.
    #[allow(clippy::type_complexity)]
    fn hex_mesh(n: usize) -> (Vec<[f64; 3]>, Vec<Vec<usize>>, Vec<u32>, Vec<u32>) {
        let np = n + 1;
        let pid = |i: usize, j: usize, k: usize| i + np * (j + np * k);
        let cid = |i: usize, j: usize, k: usize| (i + n * (j + n * k)) as u32;
        let h = 1.0 / n as f64;
        let mut points = Vec::new();
        for k in 0..np {
            for j in 0..np {
                for i in 0..np {
                    points.push([i as f64 * h, j as f64 * h, k as f64 * h]);
                }
            }
        }
        let (mut faces, mut owner, mut neighbour) = (Vec::new(), Vec::new(), Vec::new());
        for k in 0..n {
            for j in 0..n {
                for i in 0..n {
                    if i + 1 < n {
                        faces.push(vec![
                            pid(i + 1, j, k),
                            pid(i + 1, j + 1, k),
                            pid(i + 1, j + 1, k + 1),
                            pid(i + 1, j, k + 1),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i + 1, j, k));
                    }
                    if j + 1 < n {
                        faces.push(vec![
                            pid(i, j + 1, k),
                            pid(i, j + 1, k + 1),
                            pid(i + 1, j + 1, k + 1),
                            pid(i + 1, j + 1, k),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i, j + 1, k));
                    }
                    if k + 1 < n {
                        faces.push(vec![
                            pid(i, j, k + 1),
                            pid(i + 1, j, k + 1),
                            pid(i + 1, j + 1, k + 1),
                            pid(i, j + 1, k + 1),
                        ]);
                        owner.push(cid(i, j, k));
                        neighbour.push(cid(i, j, k + 1));
                    }
                }
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(0, a, b),
                    pid(0, a, b + 1),
                    pid(0, a + 1, b + 1),
                    pid(0, a + 1, b),
                ]);
                owner.push(cid(0, a, b));
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(n, a, b),
                    pid(n, a + 1, b),
                    pid(n, a + 1, b + 1),
                    pid(n, a, b + 1),
                ]);
                owner.push(cid(n - 1, a, b));
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(a, 0, b),
                    pid(a + 1, 0, b),
                    pid(a + 1, 0, b + 1),
                    pid(a, 0, b + 1),
                ]);
                owner.push(cid(a, 0, b));
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(a, n, b),
                    pid(a, n, b + 1),
                    pid(a + 1, n, b + 1),
                    pid(a + 1, n, b),
                ]);
                owner.push(cid(a, n - 1, b));
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(a, b, 0),
                    pid(a, b + 1, 0),
                    pid(a + 1, b + 1, 0),
                    pid(a + 1, b, 0),
                ]);
                owner.push(cid(a, b, 0));
            }
        }
        for a in 0..n {
            for b in 0..n {
                faces.push(vec![
                    pid(a, b, n),
                    pid(a + 1, b, n),
                    pid(a + 1, b + 1, n),
                    pid(a, b + 1, n),
                ]);
                owner.push(cid(a, b, n - 1));
            }
        }
        (points, faces, owner, neighbour)
    }

    /// PST-16: a mesh opened from binary files that are streamed in many runs gives what
    /// the whole lists give: cell centres, adjacency, boundary faces, wall faces and wall
    /// geometry (the walls are two of the six sides, so the wall cells' other faces are needed
    /// too and are the ones kept from the stream).
    #[test]
    fn test_pst_16_streamed_binary_mesh_equals_the_whole_list_results() {
        let n = 8;
        let (points, faces, owner, neighbour) = hex_mesh(n);
        let internal = neighbour.len();
        let side = n * n;
        let boundary_text = format!(
            "FoamFile\n{{\n    format ascii;\n    class polyBoundaryMesh;\n    object boundary;\n}}\n4\n(\n    left\n    {{\n        type patch;\n        nFaces {side};\n        startFace {internal};\n    }}\n    right\n    {{\n        type wall;\n        nFaces {side};\n        startFace {};\n    }}\n    sides\n    {{\n        type patch;\n        nFaces {};\n        startFace {};\n    }}\n    floor\n    {{\n        type wall;\n        nFaces {side};\n        startFace {};\n    }}\n)\n",
            internal + side,
            2 * side,
            internal + 2 * side,
            internal + 4 * side,
        );
        let boundary = parse_boundary(&boundary_text).unwrap();

        let case_dir = unique_mesh_dir("streamed-binary");
        let dir = case_dir.join("constant").join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let header = |class: &str| {
            format!(
                "FoamFile\n{{\n    version 2.0;\n    format binary;\n    arch \"LSB;label=32;scalar=64\";\n    class {class};\n    object x;\n}}\n"
            )
            .into_bytes()
        };
        let labels = |values: &[u32]| {
            let mut out = format!("{}\n(", values.len()).into_bytes();
            for v in values {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(b")\n");
            out
        };
        let mut bytes = header("vectorField");
        bytes.extend(format!("{}\n(", points.len()).into_bytes());
        for p in &points {
            for c in p {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(b")\n");
        std::fs::write(dir.join("points"), bytes).unwrap();
        let compact = CompactFaces::from_small(&faces);
        let mut offsets = vec![0u32];
        let mut all_labels = Vec::new();
        for f in &faces {
            all_labels.extend(f.iter().map(|&p| p as u32));
            offsets.push(all_labels.len() as u32);
        }
        let mut bytes = header("faceCompactList");
        bytes.extend(labels(&offsets));
        bytes.extend(labels(&all_labels));
        std::fs::write(dir.join("faces"), bytes).unwrap();
        for (name, list) in [("owner", &owner), ("neighbour", &neighbour)] {
            let mut bytes = header("labelList");
            bytes.extend(labels(list));
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        std::fs::write(dir.join("boundary"), boundary_text).unwrap();
        assert!(
            std::fs::metadata(dir.join("faces")).unwrap().len() > 8192,
            "the faces file is streamed in several runs"
        );

        let mesh = load_poly_mesh(&case_dir).unwrap();
        let centres = compute_cell_centers(&points, &compact, &owner, &neighbour);
        assert_eq!(mesh.cell_centers, centres);
        assert_eq!(
            mesh.cell_neighbours,
            compute_cell_neighbours(&owner, &neighbour)
        );
        assert_eq!(mesh.points, points);
        assert_eq!(mesh.boundary_faces.len(), faces.len() - internal);
        for (i, bf) in mesh.boundary_faces.iter().enumerate() {
            assert_eq!(bf.vertices, faces[internal + i]);
            assert_eq!(bf.owner_cell, owner[internal + i] as usize);
        }
        let walls = build_wall_faces(&points, &compact, &owner, &centres, &boundary).unwrap();
        assert_eq!(mesh.wall_faces, walls);
        assert_eq!(
            mesh.wall_faces.keys().collect::<Vec<_>>(),
            ["floor", "right"]
        );
        let geometry =
            crate::y_plus::wall_geometry(&points, &compact, &owner, &neighbour, &boundary);
        assert_eq!(mesh.wall_geometry, geometry);
        assert_eq!(geometry["right"].len(), side);
        let _ = std::fs::remove_dir_all(&case_dir);
    }
}
