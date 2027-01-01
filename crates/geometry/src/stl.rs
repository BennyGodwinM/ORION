//! STL import — ASCII and binary. TOR-01-YJ2wc3w / TOR-01-UcNx2Rb.

use crate::mesh::TriangleMesh;
use byteorder::{LittleEndian, ReadBytesExt};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StlError {
    Io(String),
    Malformed(String),
    /// The caller's cancellation flag was set while this parse was still running (TOR-01-1Dpr8YH
    /// — a cancelled import must actually stop doing work, not just have the UI stop watching).
    Cancelled,
}

impl std::fmt::Display for StlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StlError::Io(e) => write!(f, "{}", ui_text::tr!("geometry.stl.i_o_error", e = e)),
            StlError::Malformed(e) => {
                write!(f, "{}", ui_text::tr!("geometry.stl.malformed_stl", e = e))
            }
            StlError::Cancelled => {
                write!(f, "{}", ui_text::tr!("geometry.stl.import_was_cancelled"))
            }
        }
    }
}

/// Parses a binary or ASCII STL file into a `TriangleMesh`, welding duplicate vertex positions
/// so shared edges are detectable by the watertight check.
/// (GEO-01: imports ASCII and binary STL.)
pub fn parse(path: &Path) -> Result<TriangleMesh, StlError> {
    parse_cancelable(path, &AtomicBool::new(false))
}

/// Same as `parse`, but checks `cancelled` periodically while walking the file's triangles and
/// bails out with `StlError::Cancelled` as soon as it's set — so a caller running this on a
/// background thread can make a "Cancel" button actually stop the work, not just stop watching
/// for its result.
pub fn parse_cancelable(path: &Path, cancelled: &AtomicBool) -> Result<TriangleMesh, StlError> {
    let bytes = std::fs::read(path).map_err(|e| StlError::Io(e.to_string()))?;
    parse_bytes_cancelable(&bytes, cancelled)
}

pub fn parse_bytes(bytes: &[u8]) -> Result<TriangleMesh, StlError> {
    parse_bytes_cancelable(bytes, &AtomicBool::new(false))
}

pub fn parse_bytes_cancelable(
    bytes: &[u8],
    cancelled: &AtomicBool,
) -> Result<TriangleMesh, StlError> {
    if is_binary_stl(bytes) {
        parse_binary(bytes, cancelled)
    } else {
        parse_ascii(bytes, cancelled)
    }
}

/// Binary STL: an 80-byte header, then a little-endian u32 triangle count, then 50 bytes per
/// triangle (12 bytes normal + 3x12 bytes vertices + 2 bytes attribute). An ASCII STL starts
/// with the literal text "solid"; a binary one may coincidentally start with those bytes too, so
/// the length check (header + count field + count * 50 == file length) is the deciding signal.
fn is_binary_stl(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let triangle_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let expected_len = triangle_count
        .checked_mul(50)
        .and_then(|n| n.checked_add(84));
    if expected_len == Some(bytes.len()) {
        return true;
    }
    // The declared triangle count doesn't exactly account for the file's length (e.g. the file
    // was truncated or padded). A binary STL's 80-byte header is free-form text and can
    // coincidentally start with "solid" too, so that alone isn't enough to route it to the
    // ASCII parser — doing so would feed binary bytes to a UTF-8 line reader and surface a
    // confusing "invalid UTF-8" error instead of a binary-specific one. Only treat it as ASCII
    // when the whole file is both introduced by "solid" and valid UTF-8 text.
    // A UTF-8 byte-order mark or leading whitespace (both common in Windows CAD exports) comes
    // before "solid" in an otherwise ordinary ASCII file, so skip them before testing.
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = &text[text
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(text.len())..];
    let starts_with_solid = text.len() >= 5 && text[..5].eq_ignore_ascii_case(b"solid");
    !(starts_with_solid && std::str::from_utf8(bytes).is_ok())
}

fn parse_binary(bytes: &[u8], cancelled: &AtomicBool) -> Result<TriangleMesh, StlError> {
    let mut cursor = std::io::Cursor::new(&bytes[80..]);
    let triangle_count = cursor
        .read_u32::<LittleEndian>()
        .map_err(|e| StlError::Malformed(e.to_string()))?;

    // The header's triangle count is attacker-controlled and read before any of the triangle
    // data it claims to describe — trusting it for `Vec::with_capacity` lets a tiny file request
    // an arbitrarily large allocation. Each triangle is exactly 50 bytes, so the remaining bytes
    // place a hard ceiling on how many triangles can possibly follow.
    let expected_data_len = (triangle_count as usize).checked_mul(50).ok_or_else(|| {
        StlError::Malformed(
            ui_text::tr!("geometry.stl.triangle_count_too_large_for_this").to_string(),
        )
    })?;
    if expected_data_len > bytes.len().saturating_sub(84) {
        return Err(StlError::Malformed(
            ui_text::tr!("geometry.stl.triangle_count_does_not_fit_in").to_string(),
        ));
    }
    if triangle_count == 0 {
        return Err(StlError::Malformed(
            ui_text::tr!("geometry.stl.no_triangles_found_in_binary_stl").to_string(),
        ));
    }

    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(triangle_count as usize);
    let mut index_of: HashMap<[u32; 3], u32> = HashMap::new();

    for i in 0..triangle_count {
        // Checked once per triangle (not per byte) so a cancel lands promptly on a
        // multi-million-triangle file without adding measurable overhead to the parse.
        if i.is_multiple_of(4096) && cancelled.load(Ordering::Relaxed) {
            return Err(StlError::Cancelled);
        }
        // Skip the facet normal (3 f32).
        for _ in 0..3 {
            cursor
                .read_f32::<LittleEndian>()
                .map_err(|e| StlError::Malformed(e.to_string()))?;
        }
        let mut tri_indices = [0u32; 3];
        for slot in &mut tri_indices {
            let mut v = [0.0f32; 3];
            for c in &mut v {
                *c = cursor
                    .read_f32::<LittleEndian>()
                    .map_err(|e| StlError::Malformed(e.to_string()))?;
            }
            *slot = weld_vertex(&mut vertices, &mut index_of, v)?;
        }
        // Attribute byte count (2 bytes), unused.
        cursor
            .read_u16::<LittleEndian>()
            .map_err(|e| StlError::Malformed(e.to_string()))?;
        triangles.push(tri_indices);
    }

    Ok(TriangleMesh {
        vertices,
        triangles,
    })
}

fn parse_ascii(bytes: &[u8], cancelled: &AtomicBool) -> Result<TriangleMesh, StlError> {
    let reader = BufReader::new(bytes);
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut index_of: HashMap<[u32; 3], u32> = HashMap::new();
    let mut current: Vec<u32> = Vec::new();

    for (line_no, line) in reader.lines().enumerate() {
        if line_no.is_multiple_of(4096) && cancelled.load(Ordering::Relaxed) {
            return Err(StlError::Cancelled);
        }
        let line = line.map_err(|e| StlError::Io(e.to_string()))?;
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("vertex") {
            let coords: Vec<f32> = rest
                .split_whitespace()
                .map(|s| {
                    s.parse::<f32>().map_err(|_| {
                        StlError::Malformed(ui_text::tr!(
                            "geometry.stl.bad_vertex_coordinate",
                            s = s
                        ))
                    })
                })
                .collect::<Result<_, _>>()?;
            if coords.len() != 3 {
                return Err(StlError::Malformed(ui_text::tr!(
                    "geometry.stl.vertex_line_did_not_have_3",
                    trimmed = trimmed
                )));
            }
            let idx = weld_vertex(
                &mut vertices,
                &mut index_of,
                [coords[0], coords[1], coords[2]],
            )?;
            current.push(idx);
        } else if trimmed.starts_with("endfacet") {
            if current.len() != 3 {
                return Err(StlError::Malformed(ui_text::tr!(
                    "geometry.stl.facet_had_vertices_expected_3",
                    current = current.len()
                )));
            }
            triangles.push([current[0], current[1], current[2]]);
            current.clear();
        }
    }

    // A file cut off mid-facet (e.g. a partial copy) would otherwise import "successfully" with
    // its last triangle silently missing.
    if !current.is_empty() {
        return Err(StlError::Malformed(ui_text::tr!(
            "geometry.stl.file_ends_inside_a_facet_of",
            current = current.len()
        )));
    }

    if triangles.is_empty() {
        return Err(StlError::Malformed(
            ui_text::tr!("geometry.stl.no_triangles_found_in_ascii_stl").to_string(),
        ));
    }

    Ok(TriangleMesh {
        vertices,
        triangles,
    })
}

/// Welds a vertex position to an existing index if an (bit-identical) vertex already exists,
/// so triangles sharing an edge in the source file actually share indices — required for the
/// watertight check's edge-adjacency counting to work at all.
///
/// `-0.0` is folded into `0.0` first: many exporters write `-0.000000e+00` for one facet and `0`
/// for its neighbour, and the two have different bit patterns, which would otherwise split a
/// shared vertex and report a closed body as open. Non-finite coordinates (`inf`, `nan`, or the
/// equivalent bit patterns in a binary file) are rejected: they poison the bounding box and the
/// wrap/meshing grid sizing downstream.
fn weld_vertex(
    vertices: &mut Vec<[f32; 3]>,
    index_of: &mut HashMap<[u32; 3], u32>,
    v: [f32; 3],
) -> Result<u32, StlError> {
    if v.iter().any(|c| !c.is_finite()) {
        return Err(StlError::Malformed(ui_text::tr!(
            "geometry.stl.vertex_coordinate_is_not_a_finite",
            v = v[0],
            v2 = v[1],
            v3 = v[2]
        )));
    }
    let v = v.map(|c| if c == 0.0 { 0.0 } else { c });
    let key = [v[0].to_bits(), v[1].to_bits(), v[2].to_bits()];
    if let Some(&idx) = index_of.get(&key) {
        return Ok(idx);
    }
    let idx = vertices.len() as u32;
    vertices.push(v);
    index_of.insert(key, idx);
    Ok(idx)
}

/// TOR-01-UcNx2Rb: a file extension this STL importer supports (`.stl`). STEP files go through
/// the `step-import` crate's OpenCASCADE helper instead (GEO-02).
pub fn is_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("stl"))
        .unwrap_or(false)
}

/// Writes `mesh` out as an ASCII STL — the inverse of `parse`. Needed so a mesh that only ever
/// existed in memory (the imported geometry) can be handed to `snappyHexMesh` as a
/// `constant/triSurface/*.stl` file.
// not-ui-text-block: STL file
pub fn write(mesh: &TriangleMesh, path: &Path) -> Result<(), StlError> {
    use std::io::Write;
    let mut out = std::fs::File::create(path).map_err(|e| StlError::Io(e.to_string()))?;
    writeln!(out, "{}", ui_text::tr!("geometry.stl.solid_geometry"))
        .map_err(|e| StlError::Io(e.to_string()))?;
    for tri in &mesh.triangles {
        let [a, b, c] = tri.map(|i| mesh.vertices[i as usize]);
        writeln!(out, "{}", ui_text::tr!("geometry.stl.facet_normal_0_0_0"))
            .map_err(|e| StlError::Io(e.to_string()))?;
        writeln!(out, "{}", ui_text::tr!("geometry.stl.outer_loop"))
            .map_err(|e| StlError::Io(e.to_string()))?;
        for v in [a, b, c] {
            writeln!(
                out,
                "{}",
                ui_text::tr!("geometry.stl.vertex", v = v[0], v2 = v[1], v3 = v[2])
            )
            .map_err(|e| StlError::Io(e.to_string()))?;
        }
        writeln!(out, "{}", ui_text::tr!("geometry.stl.endloop"))
            .map_err(|e| StlError::Io(e.to_string()))?;
        writeln!(out, "endfacet").map_err(|e| StlError::Io(e.to_string()))?;
    }
    writeln!(out, "{}", ui_text::tr!("geometry.stl.endsolid_geometry"))
        .map_err(|e| StlError::Io(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASCII_TETRAHEDRON: &str = "\
solid tetra
  facet normal 0 0 -1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
  facet normal 0 -1 0
    outer loop
      vertex 0 0 0
      vertex 0 0 1
      vertex 1 0 0
    endloop
  endfacet
  facet normal -1 0 0
    outer loop
      vertex 0 0 0
      vertex 0 1 0
      vertex 0 0 1
    endloop
  endfacet
  facet normal 1 1 1
    outer loop
      vertex 1 0 0
      vertex 0 0 1
      vertex 0 1 0
    endloop
  endfacet
endsolid tetra
";

    /// TOR-01-YJ2wc3w: imports an ASCII STL and the resulting mesh has the exact triangle count
    /// the file declares.
    #[test]
    fn test_parse_ascii_stl_triangle_count() {
        let mesh = parse_bytes(ASCII_TETRAHEDRON.as_bytes()).expect("parse should succeed");
        assert_eq!(mesh.triangles.len(), 4);
        // 4 triangles, but only 4 distinct vertex positions (a tetrahedron) once welded.
        assert_eq!(mesh.vertices.len(), 4);
    }

    #[test]
    fn test_parse_binary_stl_triangle_count() {
        // Build a minimal binary STL for a single triangle by hand.
        let mut bytes = vec![0u8; 80]; // header
        bytes.extend_from_slice(&1u32.to_le_bytes()); // 1 triangle
                                                      // normal
        bytes.extend_from_slice(&0f32.to_le_bytes());
        bytes.extend_from_slice(&0f32.to_le_bytes());
        bytes.extend_from_slice(&(-1f32).to_le_bytes());
        // 3 vertices
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in v {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&0u16.to_le_bytes()); // attribute byte count

        assert!(is_binary_stl(&bytes));
        let mesh = parse_bytes(&bytes).expect("binary parse should succeed");
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.vertices.len(), 3);
    }

    /// A binary STL whose header claims far more triangles than the file actually has must be
    /// rejected before any allocation sized from that count — not trusted into
    /// `Vec::with_capacity`, which would let a tiny file request an enormous allocation.
    #[test]
    fn test_binary_stl_with_inflated_triangle_count_is_rejected() {
        let mut bytes = vec![0u8; 80]; // header, all zero (does not start with "solid")
        bytes.extend_from_slice(&u32::MAX.to_le_bytes()); // claims ~4 billion triangles

        assert!(is_binary_stl(&bytes));
        let result = parse_bytes(&bytes);
        assert!(matches!(result, Err(StlError::Malformed(_))));
    }

    /// A binary STL declaring zero triangles must be rejected like an empty ASCII file is,
    /// rather than succeeding with an empty mesh whose bounding box is NaN/Infinity.
    #[test]
    fn test_binary_stl_with_zero_triangles_is_rejected() {
        let mut bytes = vec![0u8; 80]; // header, all zero
        bytes.extend_from_slice(&0u32.to_le_bytes()); // 0 triangles
        assert!(is_binary_stl(&bytes));
        let result = parse_bytes(&bytes);
        assert!(matches!(result, Err(StlError::Malformed(_))));
    }

    /// A facet block with the wrong number of `vertex` lines must be rejected, not silently
    /// dropped — otherwise a corrupt ASCII STL imports with a triangle count that silently
    /// doesn't match the source file, with no warning to the user.
    #[test]
    fn test_ascii_facet_with_wrong_vertex_count_is_rejected() {
        let bad = "\
solid bad
  facet normal 0 0 -1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
    endloop
  endfacet
endsolid bad
";
        let result = parse_bytes(bad.as_bytes());
        assert!(matches!(result, Err(StlError::Malformed(_))));
    }

    /// A binary STL whose header happens to start with "solid" but whose declared triangle
    /// count doesn't match the file's length (e.g. truncated) must not be routed to the ASCII
    /// parser just because of that header text — it isn't valid UTF-8, so it stays binary and
    /// fails with a binary-specific error instead of a confusing "invalid UTF-8" one.
    #[test]
    fn test_truncated_binary_stl_with_solid_header_stays_binary() {
        // Header starts with "solid" (text a real exporter might write) but contains a raw
        // 0xFF byte right after, which is never valid UTF-8 on its own.
        let mut bytes = vec![0u8; 80];
        bytes[0..5].copy_from_slice(b"solid");
        bytes[5] = 0xFF;
        // Declare 10 triangles (needs 84 + 500 = 584 bytes) but only provide a handful more —
        // length mismatch forces the non-length branch of is_binary_stl to decide.
        bytes.extend_from_slice(&10u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 20]); // far short of the 500 bytes 10 triangles need

        assert!(
            is_binary_stl(&bytes),
            "a non-UTF-8 header starting with \"solid\" must still be classified as binary"
        );
        let result = parse_bytes(&bytes);
        assert!(
            matches!(result, Err(StlError::Malformed(_))),
            "expected a binary-specific malformed error, got {result:?}"
        );
    }

    /// A parse whose cancellation flag is already set must stop almost immediately with
    /// `StlError::Cancelled`, not run to completion — this is what makes the UI's Cancel
    /// button during import actually stop the background work, not just stop watching it.
    #[test]
    fn test_parse_binary_stops_when_cancelled() {
        let mut bytes = vec![0u8; 80];
        let triangle_count: u32 = 50_000;
        bytes.extend_from_slice(&triangle_count.to_le_bytes());
        bytes.resize(bytes.len() + triangle_count as usize * 50, 0u8);

        let cancelled = AtomicBool::new(true);
        let result = parse_bytes_cancelable(&bytes, &cancelled);
        assert_eq!(result, Err(StlError::Cancelled));
    }

    #[test]
    fn test_parse_ascii_stops_when_cancelled() {
        let mut big = String::from("solid big\n");
        for _ in 0..20_000 {
            big.push_str(
                "facet normal 0 0 -1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n\
                 endloop\nendfacet\n",
            );
        }
        big.push_str("endsolid big\n");

        let cancelled = AtomicBool::new(true);
        let result = parse_bytes_cancelable(big.as_bytes(), &cancelled);
        assert_eq!(result, Err(StlError::Cancelled));
    }

    /// TOR-01-UcNx2Rb: the importer's supported-extension check rejects anything but `.stl`.
    #[test]
    fn test_unsupported_extension_rejected() {
        assert!(is_supported_extension(Path::new("plane.stl")));
        assert!(!is_supported_extension(Path::new("plane.step")));
        assert!(!is_supported_extension(Path::new("plane.obj")));
        assert!(!is_supported_extension(Path::new("plane")));
    }

    /// `write` is the inverse of `parse`: writing a mesh out and reading it back gives the same
    /// triangle count and vertex positions (within welding, since `write` doesn't re-weld).
    #[test]
    fn test_write_then_parse_round_trips_triangle_count() {
        let mesh = TriangleMesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let path =
            std::env::temp_dir().join(format!("orion-write-roundtrip-{}.stl", std::process::id()));
        write(&mesh, &path).expect("write should succeed");
        let read_back = parse(&path).expect("parse should succeed");
        let _ = std::fs::remove_file(&path);

        assert_eq!(read_back.triangles.len(), 1);
        assert_eq!(read_back.vertices.len(), 3);
    }

    /// `-0.0` and `0.0` are the same point: a facet written with `-0.000000e+00` must share its
    /// vertex with a neighbour written with `0`, or a closed body reads as open.
    #[test]
    fn test_negative_zero_welds_to_positive_zero() {
        let text = ASCII_TETRAHEDRON.replacen("vertex 0 0 0", "vertex -0.000000e+00 0 -0", 1);
        let mesh = parse_bytes(text.as_bytes()).expect("parse should succeed");
        assert_eq!(mesh.vertices.len(), 4);
        assert!(mesh
            .vertices
            .iter()
            .flatten()
            .all(|c| !(c.is_sign_negative() && *c == 0.0)));
    }

    #[test]
    fn test_ascii_non_finite_coordinate_is_rejected() {
        for bad in ["inf", "NaN", "-inf"] {
            let text = ASCII_TETRAHEDRON.replacen("vertex 1 0 0", &format!("vertex {bad} 0 0"), 1);
            match parse_bytes(text.as_bytes()) {
                Err(StlError::Malformed(msg)) => assert!(msg.contains("finite"), "{msg}"),
                other => panic!("{bad}: expected Malformed, got {other:?}"),
            }
        }
    }

    #[test]
    fn test_binary_non_finite_coordinate_is_rejected() {
        let mut bytes = vec![0u8; 80];
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]); // normal
        for v in [[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in v {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0u8; 2]);
        assert!(matches!(parse_bytes(&bytes), Err(StlError::Malformed(_))));
    }

    /// A file cut off inside its last facet must be rejected, not imported one triangle short.
    #[test]
    fn test_ascii_truncated_inside_facet_is_rejected() {
        let cut = ASCII_TETRAHEDRON
            .rfind("    endloop")
            .expect("fixture has an endloop");
        match parse_bytes(&ASCII_TETRAHEDRON.as_bytes()[..cut]) {
            Err(StlError::Malformed(msg)) => assert!(msg.contains("ends inside a facet"), "{msg}"),
            other => panic!("expected Malformed, got {other:?}"),
        }
    }

    /// A UTF-8 BOM or leading blank line before `solid` must still route an ASCII file to the
    /// ASCII parser (the fixture is over 84 bytes, so it would otherwise be read as binary).
    #[test]
    fn test_ascii_with_bom_or_leading_whitespace_parses() {
        for prefix in ["\u{FEFF}", "\r\n  ", "\u{FEFF}\n"] {
            let text = format!("{prefix}{ASCII_TETRAHEDRON}");
            let mesh =
                parse_bytes(text.as_bytes()).unwrap_or_else(|e| panic!("prefix {prefix:?}: {e}"));
            assert_eq!(mesh.triangles.len(), 4);
        }
    }
}
