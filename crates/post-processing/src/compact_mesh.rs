//! PST-16: the compact in-memory forms a large mesh is held in, and the fast readers that build
//! them from OpenFOAM's ascii layout.
//!
//! A `Vec<Vec<usize>>` of faces costs about 90 bytes a face (a 24-byte header, a heap block and
//! eight bytes a label), and a `Vec<Vec<usize>>` of cell neighbours about 80 bytes a cell; a
//! hexahedral mesh has three faces to a cell. `CompactFaces` and `CellAdjacency` hold the same
//! lists as one offsets array and one `u32` label array each (about 28 and 32 bytes a cell).
//!
//! The ascii readers here walk the bytes once with no allocation per entry. They accept only the
//! layout OpenFOAM itself writes (an entry count, `(`, one entry after another, `)`); anything
//! else — a comment inside the list, a count that does not match, a list cut off — returns
//! `None`, and the caller falls back to the general reader whose errors name the problem.

use crate::foam_files::Cursor;

/// A vertex or cell index in a mesh list: the `usize` the rest of the crate indexes with, or
/// the `u32` the compact lists store.
pub trait Index: Copy {
    fn ix(self) -> usize;
}

impl Index for usize {
    fn ix(self) -> usize {
        self
    }
}

impl Index for u32 {
    fn ix(self) -> usize {
        self as usize
    }
}

/// Every face's point indices, back to back: face `i` is `labels[offsets[i]..offsets[i + 1]]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompactFaces {
    offsets: Vec<u32>,
    labels: Vec<u32>,
}

impl CompactFaces {
    /// An empty list with room for `faces` faces of about `per_face` points.
    pub fn with_capacity(faces: usize, per_face: usize) -> Self {
        let mut offsets = Vec::with_capacity(faces + 1);
        offsets.push(0);
        Self {
            offsets,
            labels: Vec::with_capacity(faces * per_face),
        }
    }

    /// Faces given as one `Vec` each (the form the general readers and the tests use). `None`
    /// when an index does not fit 32 bits.
    pub fn from_vecs(faces: &[Vec<usize>]) -> Option<Self> {
        let mut out = Self::with_capacity(faces.len(), 4);
        for face in faces {
            for &p in face {
                out.labels.push(u32::try_from(p).ok()?);
            }
            out.offsets.push(u32::try_from(out.labels.len()).ok()?);
        }
        Some(out)
    }

    /// Like `from_vecs` for a list that is known to fit (tests, small fixtures).
    ///
    /// # Panics
    /// When an index does not fit 32 bits.
    pub fn from_small(faces: &[Vec<usize>]) -> Self {
        Self::from_vecs(faces).expect("every point index fits 32 bits")
    }

    /// Appends one face; `false` (and nothing appended) when the labels would pass 32 bits.
    pub fn push(&mut self, face: &[u32]) -> bool {
        let Ok(end) = u32::try_from(self.labels.len() + face.len()) else {
            return false;
        };
        self.labels.extend_from_slice(face);
        self.offsets.push(end);
        true
    }

    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, face: usize) -> Option<&[u32]> {
        let (start, end) = (*self.offsets.get(face)?, *self.offsets.get(face + 1)?);
        self.labels.get(start as usize..end as usize)
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u32]> + '_ {
        self.offsets
            .windows(2)
            .map(|w| &self.labels[w[0] as usize..w[1] as usize])
    }

    /// Every face as its own `Vec` — the form the general API returns.
    pub fn to_vecs(&self) -> Vec<Vec<usize>> {
        self.iter()
            .map(|f| f.iter().map(|&p| p as usize).collect())
            .collect()
    }

    /// Faces from the offsets and labels of OpenFOAM's `faceCompactList`. `None` when they do
    /// not describe a list of faces (offsets that do not start at 0, run backwards, or end
    /// elsewhere than at the label count).
    pub fn from_offsets_and_labels(offsets: Vec<u32>, labels: Vec<u32>) -> Option<Self> {
        if offsets.first() != Some(&0)
            || offsets.last().map(|o| *o as usize) != Some(labels.len())
            || offsets.windows(2).any(|w| w[0] > w[1])
        {
            return None;
        }
        Some(Self { offsets, labels })
    }

    /// As `from_compact_parts`, with the offsets already 32-bit (no copy of them).
    pub fn from_compact_parts(offsets: &[usize], labels: Vec<u32>) -> Option<Self> {
        if offsets.first() != Some(&0)
            || offsets.last() != Some(&labels.len())
            || offsets.windows(2).any(|w| w[0] > w[1])
        {
            return None;
        }
        Some(Self {
            offsets: offsets
                .iter()
                .map(|&o| u32::try_from(o).ok())
                .collect::<Option<_>>()?,
            labels,
        })
    }
}

impl CompactFaces {
    /// All the faces as one chunk (the form `foam_files::stream_faces` hands out).
    pub fn as_chunk(&self) -> FaceChunk<'_> {
        FaceChunk {
            first: 0,
            offsets: &self.offsets,
            labels: &self.labels,
            label_base: 0,
        }
    }
}

/// Anything that can name the points of a face by its index in the mesh: every face
/// (`CompactFaces`), or just the few a computation needs (`SparseFaces`).
pub trait FaceSet {
    /// Face `face`'s point indices; `None` when the set does not hold it.
    fn face(&self, face: usize) -> Option<&[u32]>;
}

impl FaceSet for CompactFaces {
    fn face(&self, face: usize) -> Option<&[u32]> {
        self.get(face)
    }
}

/// A run of consecutive faces: face `first + i` is
/// `labels[offsets[i] - label_base .. offsets[i + 1] - label_base]`. `offsets` holds one more
/// entry than there are faces, each the face's position in the whole mesh's label list.
#[derive(Clone, Copy, Debug)]
pub struct FaceChunk<'a> {
    pub first: usize,
    pub offsets: &'a [u32],
    pub labels: &'a [u32],
    pub label_base: u32,
}

impl<'a> FaceChunk<'a> {
    /// How many faces the chunk holds.
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The faces with their index in the mesh, in order.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &'a [u32])> + 'a {
        let (first, labels, base) = (self.first, self.labels, self.label_base);
        self.offsets.windows(2).enumerate().map(move |(i, w)| {
            (
                first + i,
                &labels[(w[0] - base) as usize..(w[1] - base) as usize],
            )
        })
    }
}

/// A chosen few of a mesh's faces (kept sorted by index), for the computations that touch only
/// some — the wall faces and the faces around them — so the rest need never be held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SparseFaces {
    /// Ascending face indices.
    indices: Vec<u32>,
    faces: CompactFaces,
}

impl SparseFaces {
    /// An empty set with room for `wanted` faces.
    pub fn with_capacity(wanted: usize) -> Self {
        Self {
            faces: CompactFaces::with_capacity(wanted, 4),
            indices: Vec::with_capacity(wanted),
        }
    }

    /// Offers a run of faces; those named in `wanted` (ascending, no repeats) are kept. Chunks
    /// must be offered in face order.
    pub fn offer(&mut self, wanted: &[u32], chunk: &FaceChunk<'_>) {
        let last = chunk.first + chunk.len();
        let mut at = wanted.partition_point(|&w| (w as usize) < chunk.first);
        while let Some(&w) = wanted.get(at) {
            let w = w as usize;
            if w >= last {
                break;
            }
            let i = w - chunk.first;
            let (start, end) = (chunk.offsets[i], chunk.offsets[i + 1]);
            self.indices.push(w as u32);
            let ok = self.faces.push(
                &chunk.labels
                    [(start - chunk.label_base) as usize..(end - chunk.label_base) as usize],
            );
            debug_assert!(ok, "a sparse selection of a 32-bit label list fits 32 bits");
            at += 1;
        }
    }

    /// How many faces are held.
    pub fn len(&self) -> usize {
        self.indices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

impl FaceSet for SparseFaces {
    fn face(&self, face: usize) -> Option<&[u32]> {
        let at = self
            .indices
            .binary_search(&u32::try_from(face).ok()?)
            .ok()?;
        self.faces.get(at)
    }
}

/// For each cell, the cells that share an internal face with it, in the order the internal
/// faces list them — one offsets array and one `u32` array.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellAdjacency {
    offsets: Vec<u32>,
    targets: Vec<u32>,
}

impl CellAdjacency {
    /// `owner[f]` and `neighbour[f]` name the two cells of internal face `f` (the first
    /// `neighbour.len()` faces). Every cell index must be below `cell_count`.
    ///
    /// The offsets are 32-bit (half the memory of `usize` ones): a mesh whose faces are read
    /// from a 32-bit label file has fewer than 1.5 billion internal faces, so the 2 x faces
    /// links fit.
    ///
    /// # Panics
    /// When there are more than 2,147,483,647 internal faces.
    pub fn from_faces(owner: &[u32], neighbour: &[u32], cell_count: usize) -> Self {
        assert!(
            neighbour.len() <= (u32::MAX / 2) as usize,
            "the internal faces fit 32-bit links"
        );
        let mut offsets = vec![0u32; cell_count + 1];
        for (f, &n) in neighbour.iter().enumerate() {
            offsets[owner[f] as usize + 1] += 1;
            offsets[n as usize + 1] += 1;
        }
        for i in 0..cell_count {
            offsets[i + 1] += offsets[i];
        }
        let mut targets = vec![0u32; offsets[cell_count] as usize];
        // The write position of each cell: `offsets` itself is advanced and then shifted back,
        // so no second array of cell_count entries is held.
        for (f, &n) in neighbour.iter().enumerate() {
            let o = owner[f] as usize;
            targets[offsets[o] as usize] = n;
            offsets[o] += 1;
            targets[offsets[n as usize] as usize] = owner[f];
            offsets[n as usize] += 1;
        }
        // Each entry now holds the start of the next cell: shift back by one.
        for i in (1..=cell_count).rev() {
            offsets[i] = offsets[i - 1];
        }
        if let Some(first) = offsets.first_mut() {
            *first = 0;
        }
        Self { offsets, targets }
    }

    /// Neighbour lists given as one `Vec` each (tests, and the line-plot fixtures).
    pub fn from_lists(lists: &[Vec<usize>]) -> Self {
        let mut out = Self {
            offsets: vec![0],
            targets: Vec::new(),
        };
        for list in lists {
            out.targets.extend(list.iter().map(|&n| n as u32));
            out.offsets.push(out.targets.len() as u32);
        }
        out
    }

    /// Every cell's neighbours as its own `Vec` (what a test edits and `from_lists` takes back).
    pub fn to_lists(&self) -> Vec<Vec<usize>> {
        self.iter()
            .map(|l| l.iter().map(|&n| n as usize).collect())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The cells next to `cell`; `None` when `cell` is not in the mesh.
    pub fn get(&self, cell: usize) -> Option<&[u32]> {
        let (start, end) = (*self.offsets.get(cell)?, *self.offsets.get(cell + 1)?);
        self.targets.get(start as usize..end as usize)
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u32]> + '_ {
        self.offsets
            .windows(2)
            .map(|w| &self.targets[w[0] as usize..w[1] as usize])
    }
}

impl std::ops::Index<usize> for CellAdjacency {
    type Output = [u32];
    fn index(&self, cell: usize) -> &[u32] {
        self.get(cell).expect("a cell of the mesh")
    }
}

fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos += 1;
    }
    pos
}

/// A non-negative integer at `pos`: its value and the position after it.
fn read_uint(bytes: &[u8], pos: usize) -> Option<(u64, usize)> {
    let mut value: u64 = 0;
    let mut at = pos;
    while let Some(&b) = bytes.get(at) {
        if !b.is_ascii_digit() {
            break;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(b - b'0'))?;
        at += 1;
    }
    (at > pos).then_some((value, at))
}

/// A list's entry count and the position just after its `(`, starting at `start` (the end of
/// the FoamFile header). Comment lines between the header and the count are skipped.
fn list_start(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let mut cursor = Cursor { bytes, pos: start };
    cursor.skip_blank();
    let (count, at) = read_uint(bytes, cursor.pos)?;
    let at = skip_ws(bytes, at);
    (bytes.get(at) == Some(&b'(')).then_some((usize::try_from(count).ok()?, at + 1))
}

/// The `)` that must follow the last entry.
fn list_end(bytes: &[u8], pos: usize) -> Option<()> {
    (bytes.get(skip_ws(bytes, pos)) == Some(&b')')).then_some(())
}

/// A list of labels (`owner`, `neighbour`), one after another.
pub(crate) fn fast_labels(bytes: &[u8], start: usize) -> Option<Vec<u32>> {
    let (count, mut pos) = list_start(bytes, start)?;
    // The count is checked against the bytes left (an entry takes at least two) before
    // anything is sized from it.
    if count > bytes.len().saturating_sub(pos) / 2 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        pos = skip_ws(bytes, pos);
        let (value, next) = read_uint(bytes, pos)?;
        out.push(u32::try_from(value).ok()?);
        pos = next;
    }
    list_end(bytes, pos)?;
    Some(out)
}

/// The `points` list: `(x y z)` entries.
pub(crate) fn fast_points(bytes: &[u8], start: usize) -> Option<Vec<[f64; 3]>> {
    let (count, mut pos) = list_start(bytes, start)?;
    if count > bytes.len().saturating_sub(pos) / 6 {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        pos = skip_ws(bytes, pos);
        if bytes.get(pos) != Some(&b'(') {
            return None;
        }
        pos += 1;
        let mut p = [0.0f64; 3];
        for c in &mut p {
            pos = skip_ws(bytes, pos);
            let end = pos
                + bytes[pos..]
                    .iter()
                    .take_while(|b| !b.is_ascii_whitespace() && **b != b')')
                    .count();
            *c = std::str::from_utf8(&bytes[pos..end]).ok()?.parse().ok()?;
            pos = end;
        }
        pos = skip_ws(bytes, pos);
        if bytes.get(pos) != Some(&b')') {
            return None;
        }
        pos += 1;
        out.push(p);
    }
    list_end(bytes, pos)?;
    Some(out)
}

/// The `faces` list: `n(a b c ...)` entries.
pub(crate) fn fast_faces(bytes: &[u8], start: usize) -> Option<CompactFaces> {
    let (count, mut pos) = list_start(bytes, start)?;
    if count > bytes.len().saturating_sub(pos) / 7 {
        return None;
    }
    let mut out = CompactFaces::with_capacity(count, 4);
    for _ in 0..count {
        pos = skip_ws(bytes, pos);
        let (n, next) = read_uint(bytes, pos)?;
        // OpenFOAM writes a face of more than 10 points over several lines: `11\n(\n3\n...\n)`.
        let next = skip_ws(bytes, next);
        if n < 3 || bytes.get(next) != Some(&b'(') {
            return None;
        }
        pos = next + 1;
        for _ in 0..n {
            pos = skip_ws(bytes, pos);
            let (value, next) = read_uint(bytes, pos)?;
            out.labels.push(u32::try_from(value).ok()?);
            pos = next;
        }
        pos = skip_ws(bytes, pos);
        if bytes.get(pos) != Some(&b')') {
            return None;
        }
        pos += 1;
        out.offsets.push(u32::try_from(out.labels.len()).ok()?);
    }
    list_end(bytes, pos)?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "FoamFile\n{\n    format ascii;\n}\n";

    fn body(text: &str) -> Vec<u8> {
        format!("{HEADER}{text}").into_bytes()
    }

    /// The header's end, as `parse_header` reports it, for these hand-made files.
    fn start(bytes: &[u8]) -> usize {
        crate::foam_files::parse_header(bytes).unwrap().end
    }

    /// A face of more than 10 points is written over several lines by OpenFOAM (a polyhedral
    /// mesh from `polyDualMesh` has them); both the fast and the slow reader take it.
    #[test]
    fn test_long_face_written_over_several_lines_is_read() {
        let text = "3\n(\n3(0 1 2)\n11\n(\n0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n)\n4(1 2 3 4)\n)\n";
        let b = body(text);
        let fast = fast_faces(&b, start(&b)).expect("fast read");
        assert_eq!(fast.to_vecs()[1], (0..=10).collect::<Vec<_>>());
        assert_eq!(fast.to_vecs().len(), 3);
        let slow = crate::poly_mesh::parse_faces(text).expect("slow read");
        assert_eq!(slow, fast.to_vecs());
    }

    #[test]
    fn test_pst_16_fast_labels_read_the_openfoam_layout_and_refuse_anything_else() {
        let ok = body("// a comment\n3\n(\n0\n7\n300000\n)\n\n// footer\n");
        assert_eq!(fast_labels(&ok, start(&ok)), Some(vec![0, 7, 300_000]));
        let one_line = body("2(4 5)\n");
        assert_eq!(fast_labels(&one_line, start(&one_line)), Some(vec![4, 5]));
        // A count that does not match, a list cut off, and a value that is not a label.
        for bad in [
            "3\n(\n0\n7\n)\n",
            "3\n(\n0\n7\n9\n",
            "2\n(\n0\n-1\n)\n",
            "2\n(\n0\n1.5\n)\n",
        ] {
            let b = body(bad);
            assert_eq!(fast_labels(&b, start(&b)), None, "{bad}");
        }
    }

    #[test]
    fn test_pst_16_fast_points_and_faces_match_the_general_parsers() {
        let points = body("2\n(\n(0 0 0)\n(1.5e-3 -2 3.25)\n)\n");
        assert_eq!(
            fast_points(&points, start(&points)),
            Some(vec![[0.0, 0.0, 0.0], [1.5e-3, -2.0, 3.25]])
        );
        let faces = body("2\n(\n4(0 1 2 3)\n3(4 5 6)\n)\n");
        let compact = fast_faces(&faces, start(&faces)).unwrap();
        assert_eq!(compact.to_vecs(), vec![vec![0, 1, 2, 3], vec![4, 5, 6]]);
        assert_eq!(compact.get(1), Some(&[4u32, 5, 6][..]));
        assert_eq!(compact.get(2), None);
        // A face of two points is not a face; a point with two coordinates is not a point.
        let bad_face = body("1\n(\n2(0 1)\n)\n");
        assert!(fast_faces(&bad_face, start(&bad_face)).is_none());
        let bad_point = body("1\n(\n(0 0)\n)\n");
        assert!(fast_points(&bad_point, start(&bad_point)).is_none());
    }

    #[test]
    fn test_pst_16_cell_adjacency_keeps_the_face_order_of_the_vec_form() {
        // Faces: 0-1, 0-2, 1-2. Cell 0's neighbours in face order are 1, 2; cell 2's are 0, 1.
        let adjacency = CellAdjacency::from_faces(&[0, 0, 1], &[1, 2, 2], 3);
        assert_eq!(&adjacency[0], &[1, 2]);
        assert_eq!(&adjacency[1], &[0, 2]);
        assert_eq!(&adjacency[2], &[0, 1]);
        assert_eq!(adjacency.len(), 3);
        assert!(adjacency.get(3).is_none());
        assert_eq!(
            adjacency,
            CellAdjacency::from_lists(&[vec![1, 2], vec![0, 2], vec![0, 1]])
        );
    }

    /// A list the fast reader refuses (a comment between entries) is still read, by the general
    /// reader, to the same labels — and a count that is wrong is still named, not guessed.
    #[test]
    fn test_pst_16_the_general_reader_takes_over_where_the_fast_one_declines() {
        let dir = std::env::temp_dir().join(format!("orion-compact-mesh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("owner");
        std::fs::write(&path, body("3\n(\n0\n// a note\n1\n2\n)\n")).unwrap();
        assert_eq!(
            crate::foam_files::read_labels_u32(&path).unwrap(),
            vec![0, 1, 2]
        );
        std::fs::write(&path, body("4\n(\n0\n1\n2\n)\n")).unwrap();
        assert!(crate::foam_files::read_labels_u32(&path).is_err());
        let big = dir.join("big");
        std::fs::write(&big, body("1\n(\n4294967296\n)\n")).unwrap();
        let error = crate::foam_files::read_labels_u32(&big).unwrap_err();
        assert!(error.detail.contains("4,294,967,295"), "{}", error.detail);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
