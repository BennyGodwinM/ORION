//! Wavefront OBJ import (GEO-03): `v` vertices and `f` faces (`v`, `v/vt`, `v//vn`, `v/vt/vn`
//! forms, negative relative indices, polygons fan-triangulated). Every other record is ignored.

use crate::mesh::TriangleMesh;
use crate::mesh_file::{malformed, MeshBuilder, MeshFileError, CANCEL_CHECK_INTERVAL};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::mesh_file::is_obj_extension as is_supported_extension;

/// Reads an OBJ file into a welded triangle mesh.
pub fn parse(path: &Path) -> Result<TriangleMesh, MeshFileError> {
    parse_cancelable(path, &AtomicBool::new(false))
}

/// [`parse`], stopping with [`MeshFileError::Cancelled`] soon after `cancelled` is set.
pub fn parse_cancelable(
    path: &Path,
    cancelled: &AtomicBool,
) -> Result<TriangleMesh, MeshFileError> {
    let bytes = std::fs::read(path).map_err(|e| MeshFileError::Io(e.to_string()))?;
    parse_bytes_cancelable(&bytes, cancelled)
}

pub fn parse_bytes(bytes: &[u8]) -> Result<TriangleMesh, MeshFileError> {
    parse_bytes_cancelable(bytes, &AtomicBool::new(false))
}

pub fn parse_bytes_cancelable(
    bytes: &[u8],
    cancelled: &AtomicBool,
) -> Result<TriangleMesh, MeshFileError> {
    let text = String::from_utf8_lossy(bytes);
    let mut builder = MeshBuilder::default();
    let mut raw: Vec<usize> = Vec::new();
    // Backslash at the end of a line continues the record on the next line.
    let mut pending = String::new();
    for (n, line) in text.lines().enumerate() {
        if n.is_multiple_of(CANCEL_CHECK_INTERVAL) && cancelled.load(Ordering::Relaxed) {
            return Err(MeshFileError::Cancelled);
        }
        let line = line.split('#').next().unwrap_or("").trim_end();
        let record: &str = if let Some(head) = line.strip_suffix('\\') {
            pending.push_str(head);
            pending.push(' ');
            continue;
        } else if pending.is_empty() {
            line
        } else {
            pending.push_str(line);
            &pending
        };
        let mut words = record.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut c = [0.0_f64; 3];
                for slot in &mut c {
                    *slot = words
                        .next()
                        .and_then(|w| w.parse::<f64>().ok())
                        .ok_or_else(|| {
                            malformed(format!(
                                "vertex record on line {} does not have three numbers; fix that \
                                 line and import again",
                                n + 1
                            ))
                        })?;
                }
                builder.add_point(c)?;
            }
            Some("f") => {
                raw.clear();
                let count = builder.point_count() as i64;
                for w in words {
                    let first = w.split('/').next().unwrap_or("");
                    let i: i64 = first.parse().map_err(|_| {
                        malformed(format!(
                            "face record on line {} has an unreadable vertex index \"{}\"; fix \
                             that line and import again",
                            n + 1,
                            first.chars().take(20).collect::<String>()
                        ))
                    })?;
                    let zero_based = match i {
                        0 => {
                            return Err(malformed(format!(
                                "face record on line {} uses vertex index 0, but OBJ counts \
                                 from 1; re-export the file from its source",
                                n + 1
                            )))
                        }
                        i if i > 0 => i - 1,
                        i => count + i,
                    };
                    if zero_based < 0 || zero_based >= count {
                        return Err(malformed(format!(
                            "face record on line {} refers to vertex {} which is not defined \
                             before it; re-export the file from its source",
                            n + 1,
                            i
                        )));
                    }
                    raw.push(zero_based as usize);
                }
                builder.add_polygon(&raw).map_err(|e| match e {
                    MeshFileError::Malformed(m) => {
                        malformed(format!("face record on line {}: {m}", n + 1))
                    }
                    other => other,
                })?;
            }
            _ => {}
        }
        pending.clear();
    }
    builder.finish("OBJ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBE: &str = "# cube 2 x 3 x 4 with quads\n\
        o cube\n\
        v 0 0 0\nv 2 0 0\nv 2 3 0\nv 0 3 0\nv 0 0 4\nv 2 0 4\nv 2 3 4\nv 0 3 4\n\
        vt 0 0\nvn 0 0 1\n\
        usemtl m\n\
        f 1 4 3 2\nf 5/1 6/1 7/1 8/1\nf 1/1/1 2/1/1 6/1/1 5/1/1\n\
        f 2//1 3//1 7//1 6//1\nf 3 4 8 7\nf 4 1 5 8\n";

    #[test]
    fn quads_are_fan_triangulated_and_bounds_exact() {
        let m = parse_bytes(CUBE.as_bytes()).unwrap();
        assert_eq!(m.vertices.len(), 8);
        assert_eq!(m.triangles.len(), 12);
        let b = m.bounding_box();
        assert_eq!(b.min, [0.0; 3]);
        assert_eq!(b.max, [2.0, 3.0, 4.0]);
    }

    #[test]
    fn negative_indices_count_back_from_the_latest_vertex() {
        let m = parse_bytes(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n").unwrap();
        assert_eq!(m.triangles, vec![[0, 1, 2]]);
    }

    #[test]
    fn line_continuation_and_comments() {
        let m = parse_bytes(b"v 0 0 0 # origin\nv 1 0 0\nv 0 1 0\nf 1 \\\n 2 3\n").unwrap();
        assert_eq!(m.triangles.len(), 1);
    }

    #[test]
    fn errors_name_problem_and_fix_without_paths() {
        for bad in [
            &b"v 0 0 0\nf 1 2 3\n"[..],
            b"v 0 0\n",
            b"v 0 0 0\nv 1 0 0\nf 1 2\n",
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n",
            b"v 0 0 0\n",
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 x 3\n",
        ] {
            let e = parse_bytes(bad).unwrap_err().to_string();
            assert!(!e.is_empty());
        }
        let e = parse_bytes(b"v 0 0 0\n").unwrap_err().to_string();
        assert!(e.contains("no faces") && e.contains("import again"), "{e}");
    }

    #[test]
    fn cancellation_stops_the_parse() {
        let flag = AtomicBool::new(true);
        assert_eq!(
            parse_bytes_cancelable(CUBE.as_bytes(), &flag),
            Err(MeshFileError::Cancelled)
        );
    }
}
