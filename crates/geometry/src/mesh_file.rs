//! Shared pieces of the OBJ and PLY importers (GEO-03): the error type, extension checks and
//! the vertex-welding mesh builder.

use crate::mesh::TriangleMesh;
use std::collections::HashMap;
use std::path::Path;

/// How many records the parsers read between two looks at the cancellation flag.
pub(crate) const CANCEL_CHECK_INTERVAL: usize = 4096;

/// Why an OBJ or PLY import failed. Messages name the problem and the fix; they never carry
/// the file's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshFileError {
    /// The file could not be read from disk.
    Io(String),
    /// The file's content is not valid for its format.
    Malformed(String),
    /// The cancellation flag was set while the parse ran.
    Cancelled,
}

impl std::fmt::Display for MeshFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeshFileError::Io(e) => write!(
                f,
                "the file could not be read ({e}); check that it exists and is not open elsewhere"
            ),
            MeshFileError::Malformed(e) => write!(f, "{e}"),
            MeshFileError::Cancelled => write!(f, "import was cancelled"),
        }
    }
}

impl std::error::Error for MeshFileError {}

pub(crate) fn malformed(problem: impl Into<String>) -> MeshFileError {
    MeshFileError::Malformed(problem.into())
}

fn has_extension(path: &Path, names: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| names.iter().any(|n| e.eq_ignore_ascii_case(n)))
}

/// `true` for `.obj` files (any letter case).
pub fn is_obj_extension(path: &Path) -> bool {
    has_extension(path, &["obj"])
}

/// `true` for `.ply` files (any letter case).
pub fn is_ply_extension(path: &Path) -> bool {
    has_extension(path, &["ply"])
}

/// Builds a [`TriangleMesh`] from raw points and polygons, welding points at identical
/// positions (as the STL importer does, so shared edges show up in the watertight check) and
/// fan-triangulating polygons.
#[derive(Default)]
pub(crate) struct MeshBuilder {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    index_of: HashMap<[u32; 3], u32>,
    /// Welded index of each raw point, by raw index.
    welded: Vec<u32>,
}

impl MeshBuilder {
    pub fn with_capacity(points: usize, faces: usize) -> Self {
        MeshBuilder {
            vertices: Vec::new(),
            triangles: Vec::with_capacity(faces.min(1 << 24)),
            index_of: HashMap::with_capacity(points.min(1 << 24)),
            welded: Vec::with_capacity(points.min(1 << 24)),
        }
    }

    pub fn point_count(&self) -> usize {
        self.welded.len()
    }

    /// Adds the next raw point.
    pub fn add_point(&mut self, p: [f64; 3]) -> Result<(), MeshFileError> {
        if !p.iter().all(|c| c.is_finite()) {
            return Err(malformed(format!(
                "a vertex coordinate is not a finite number ({} {} {}); fix or remove that \
                 vertex and import again",
                p[0], p[1], p[2]
            )));
        }
        let v = p.map(|c| {
            let c = c as f32;
            if c == 0.0 {
                0.0
            } else {
                c
            }
        });
        if !v.iter().all(|c| c.is_finite()) {
            return Err(malformed(
                "a vertex coordinate is too large to hold; check the file's units and import again",
            ));
        }
        let key = v.map(f32::to_bits);
        let next = self.vertices.len() as u32;
        let idx = *self.index_of.entry(key).or_insert_with(|| {
            self.vertices.push(v);
            next
        });
        self.welded.push(idx);
        Ok(())
    }

    /// Adds a polygon given by raw point indices, fan-triangulated from its first point.
    /// Triangles that collapse after welding are dropped.
    pub fn add_polygon(&mut self, raw: &[usize]) -> Result<(), MeshFileError> {
        if raw.len() < 3 {
            return Err(malformed(
                "a face has fewer than three vertices; remove it and import again",
            ));
        }
        let mut idx = Vec::with_capacity(raw.len());
        for &r in raw {
            match self.welded.get(r) {
                Some(&w) => idx.push(w),
                None => {
                    return Err(malformed(format!(
                        "a face refers to vertex {} but the file defines only {} vertices; \
                         re-export the file from its source",
                        r + 1,
                        self.welded.len()
                    )))
                }
            }
        }
        for k in 1..idx.len() - 1 {
            let t = [idx[0], idx[k], idx[k + 1]];
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                self.triangles.push(t);
            }
        }
        Ok(())
    }

    pub fn finish(self, format: &str) -> Result<TriangleMesh, MeshFileError> {
        if self.triangles.is_empty() {
            return Err(malformed(format!(
                "the {format} file has no faces; export a surface (not only points or lines) \
                 and import again"
            )));
        }
        Ok(TriangleMesh {
            vertices: self.vertices,
            triangles: self.triangles,
        })
    }
}
