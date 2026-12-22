//! Stanford PLY import (GEO-03): `ascii`, `binary_little_endian` and `binary_big_endian`
//! files; vertex `x`/`y`/`z` of any numeric type; `face` lists of any count/index types
//! (`vertex_indices` or `vertex_index`), polygons fan-triangulated. Other elements and extra
//! properties are skipped.

use crate::mesh::TriangleMesh;
use crate::mesh_file::{malformed, MeshBuilder, MeshFileError, CANCEL_CHECK_INTERVAL};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::mesh_file::is_ply_extension as is_supported_extension;

/// Reads a PLY file into a welded triangle mesh.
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

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Ascii,
    Little,
    Big,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Ty {
    fn parse(name: &str) -> Option<Ty> {
        Some(match name {
            "char" | "int8" => Ty::I8,
            "uchar" | "uint8" => Ty::U8,
            "short" | "int16" => Ty::I16,
            "ushort" | "uint16" => Ty::U16,
            "int" | "int32" => Ty::I32,
            "uint" | "uint32" => Ty::U32,
            "float" | "float32" => Ty::F32,
            "double" | "float64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::I8 | Ty::U8 => 1,
            Ty::I16 | Ty::U16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::F64 => 8,
        }
    }
}

struct Property {
    name: String,
    ty: Ty,
    /// `Some(count type)` for a list property.
    list: Option<Ty>,
}

struct Element {
    name: String,
    count: usize,
    props: Vec<Property>,
}

fn truncated() -> MeshFileError {
    malformed("the PLY data ends early; re-export the file from its source")
}

/// Reads one value of type `ty` from a binary stream.
fn read_binary(data: &[u8], pos: &mut usize, ty: Ty, big: bool) -> Result<f64, MeshFileError> {
    let n = ty.size();
    let slice = data.get(*pos..*pos + n).ok_or_else(truncated)?;
    *pos += n;
    let mut b = [0u8; 8];
    b[..n].copy_from_slice(slice);
    if big {
        b[..n].reverse();
    }
    Ok(match ty {
        Ty::I8 => b[0] as i8 as f64,
        Ty::U8 => b[0] as f64,
        Ty::I16 => i16::from_le_bytes([b[0], b[1]]) as f64,
        Ty::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
        Ty::I32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        Ty::U32 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        Ty::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        Ty::F64 => f64::from_le_bytes(b),
    })
}

/// A source of numbers: whitespace-separated text or a binary stream.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    format: Format,
}

impl Reader<'_> {
    fn next(&mut self, ty: Ty) -> Result<f64, MeshFileError> {
        if self.format == Format::Ascii {
            while self.data.get(self.pos).is_some_and(u8::is_ascii_whitespace) {
                self.pos += 1;
            }
            let start = self.pos;
            while self
                .data
                .get(self.pos)
                .is_some_and(|b| !b.is_ascii_whitespace())
            {
                self.pos += 1;
            }
            if start == self.pos {
                return Err(truncated());
            }
            std::str::from_utf8(&self.data[start..self.pos])
                .ok()
                .and_then(|w| w.parse::<f64>().ok())
                .ok_or_else(|| {
                    malformed("the PLY data holds a value that is not a number; fix it or re-export the file")
                })
        } else {
            read_binary(self.data, &mut self.pos, ty, self.format == Format::Big)
        }
    }
}

pub fn parse_bytes_cancelable(
    bytes: &[u8],
    cancelled: &AtomicBool,
) -> Result<TriangleMesh, MeshFileError> {
    if !bytes.starts_with(b"ply") {
        return Err(malformed(
            "the file is not PLY data (it does not start with \"ply\"); export the geometry as PLY and import that",
        ));
    }
    // Header: lines up to "end_header".
    let mut pos = 0;
    let mut format = None;
    let mut elements: Vec<Element> = Vec::new();
    let mut ended = false;
    while pos < bytes.len() {
        let end = bytes[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| pos + i);
        let line = String::from_utf8_lossy(&bytes[pos..end]);
        pos = (end + 1).min(bytes.len());
        let line = line.trim();
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first().copied() {
            Some("format") => {
                format = Some(match w.get(1).copied() {
                    Some("ascii") => Format::Ascii,
                    Some("binary_little_endian") => Format::Little,
                    Some("binary_big_endian") => Format::Big,
                    _ => {
                        return Err(malformed(
                            "the PLY format line is not ascii, binary_little_endian or \
                             binary_big_endian; re-export the file as PLY",
                        ))
                    }
                })
            }
            Some("element") => {
                let count = w.get(2).and_then(|c| c.parse::<usize>().ok());
                match (w.get(1), count) {
                    (Some(name), Some(count)) => elements.push(Element {
                        name: name.to_string(),
                        count,
                        props: Vec::new(),
                    }),
                    _ => {
                        return Err(malformed(
                            "a PLY element line is incomplete; re-export the file",
                        ))
                    }
                }
            }
            Some("property") => {
                let el = elements.last_mut().ok_or_else(|| {
                    malformed("a PLY property comes before any element; re-export the file")
                })?;
                let bad = || {
                    malformed("a PLY property uses an unknown type; re-export the file with standard PLY types")
                };
                let prop = if w.get(1) == Some(&"list") {
                    let count_ty = w.get(2).and_then(|t| Ty::parse(t)).ok_or_else(bad)?;
                    let ty = w.get(3).and_then(|t| Ty::parse(t)).ok_or_else(bad)?;
                    Property {
                        name: w.get(4).unwrap_or(&"").to_string(),
                        ty,
                        list: Some(count_ty),
                    }
                } else {
                    Property {
                        name: w.get(2).unwrap_or(&"").to_string(),
                        ty: w.get(1).and_then(|t| Ty::parse(t)).ok_or_else(bad)?,
                        list: None,
                    }
                };
                el.props.push(prop);
            }
            Some("end_header") => {
                ended = true;
                break;
            }
            _ => {}
        }
    }
    let format =
        format.ok_or_else(|| malformed("the PLY header has no format line; re-export the file"))?;
    if !ended {
        return Err(malformed(
            "the PLY header has no end_header line; re-export the file",
        ));
    }
    let mut reader = Reader {
        data: bytes,
        pos,
        format,
    };
    let find_xyz = |el: &Element| -> Option<[usize; 3]> {
        let at = |n: &str| {
            el.props
                .iter()
                .position(|p| p.name == n && p.list.is_none())
        };
        Some([at("x")?, at("y")?, at("z")?])
    };
    let vertex_count: usize = elements
        .iter()
        .filter(|e| e.name == "vertex")
        .map(|e| e.count)
        .sum();
    let face_count: usize = elements
        .iter()
        .filter(|e| e.name == "face")
        .map(|e| e.count)
        .sum();
    // The counts are only used for capacity hints, bounded by what the file can hold.
    let mut builder =
        MeshBuilder::with_capacity(vertex_count.min(bytes.len()), face_count.min(bytes.len()));
    let mut seen_vertex = false;
    let mut work = 0usize;
    for el in &elements {
        let is_vertex = el.name == "vertex";
        let is_face = el.name == "face";
        let xyz = if is_vertex {
            Some(find_xyz(el).ok_or_else(|| {
                malformed("the PLY vertex element has no x, y and z properties; re-export the file with coordinates")
            })?)
        } else {
            None
        };
        let index_prop = if is_face {
            el.props
                .iter()
                .position(|p| {
                    p.list.is_some() && (p.name == "vertex_indices" || p.name == "vertex_index")
                })
                .or_else(|| el.props.iter().position(|p| p.list.is_some()))
        } else {
            None
        };
        if is_face && index_prop.is_none() {
            return Err(malformed(
                "the PLY face element has no vertex index list; re-export the file with faces",
            ));
        }
        let mut raw: Vec<usize> = Vec::new();
        for _ in 0..el.count {
            work += 1;
            if work.is_multiple_of(CANCEL_CHECK_INTERVAL) && cancelled.load(Ordering::Relaxed) {
                return Err(MeshFileError::Cancelled);
            }
            let mut point = [0.0_f64; 3];
            raw.clear();
            for (pi, prop) in el.props.iter().enumerate() {
                match prop.list {
                    None => {
                        let v = reader.next(prop.ty)?;
                        if let Some(axes) = xyz {
                            for (a, &slot) in axes.iter().enumerate() {
                                if slot == pi {
                                    point[a] = v;
                                }
                            }
                        }
                    }
                    Some(count_ty) => {
                        let n = reader.next(count_ty)?;
                        if !(0.0..=1.0e7).contains(&n) {
                            return Err(malformed(
                                "a PLY list has an impossible length; re-export the file",
                            ));
                        }
                        let keep = index_prop == Some(pi);
                        for _ in 0..n as usize {
                            let v = reader.next(prop.ty)?;
                            if keep {
                                if v < 0.0 || v.fract() != 0.0 {
                                    return Err(malformed(
                                        "a PLY face holds a vertex index that is not a whole non-negative number; re-export the file",
                                    ));
                                }
                                raw.push(v as usize);
                            }
                        }
                    }
                }
            }
            if is_vertex {
                builder.add_point(point)?;
                seen_vertex = true;
            } else if is_face {
                builder.add_polygon(&raw)?;
            }
        }
    }
    if !seen_vertex {
        return Err(malformed(
            "the PLY file has no vertices; export a surface and import again",
        ));
    }
    builder.finish("PLY")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 x 3 x 4 box: 8 vertices, 6 quad faces.
    const POINTS: [[f64; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 3.0, 0.0],
        [0.0, 3.0, 0.0],
        [0.0, 0.0, 4.0],
        [2.0, 0.0, 4.0],
        [2.0, 3.0, 4.0],
        [0.0, 3.0, 4.0],
    ];
    const QUADS: [[u32; 4]; 6] = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];

    fn ascii() -> Vec<u8> {
        let mut s = String::from(
            "ply\nformat ascii 1.0\ncomment box\nelement vertex 8\nproperty float x\n\
             property float y\nproperty float z\nproperty uchar red\n\
             element face 6\nproperty list uchar int vertex_indices\nend_header\n",
        );
        for p in POINTS {
            s.push_str(&format!("{} {} {} 255\n", p[0], p[1], p[2]));
        }
        for q in QUADS {
            s.push_str(&format!("4 {} {} {} {}\n", q[0], q[1], q[2], q[3]));
        }
        s.into_bytes()
    }

    fn binary(big: bool) -> Vec<u8> {
        let name = if big { "big" } else { "little" };
        let mut b = format!(
            "ply\nformat binary_{name}_endian 1.0\nelement vertex 8\nproperty double x\n\
             property double y\nproperty double z\nproperty short flags\n\
             element face 6\nproperty list uchar uint vertex_indices\nproperty float quality\n\
             end_header\n"
        )
        .into_bytes();
        let put = |b: &mut Vec<u8>, le: &[u8]| {
            if big {
                b.extend(le.iter().rev());
            } else {
                b.extend_from_slice(le);
            }
        };
        for p in POINTS {
            for c in p {
                put(&mut b, &c.to_le_bytes());
            }
            put(&mut b, &7i16.to_le_bytes());
        }
        for q in QUADS {
            b.push(4);
            for i in q {
                put(&mut b, &i.to_le_bytes());
            }
            put(&mut b, &1.5f32.to_le_bytes());
        }
        b
    }

    fn check(m: &TriangleMesh) {
        assert_eq!(m.vertices.len(), 8);
        assert_eq!(m.triangles.len(), 12);
        let b = m.bounding_box();
        assert_eq!(b.min, [0.0; 3]);
        assert_eq!(b.max, [2.0, 3.0, 4.0]);
    }

    #[test]
    fn ascii_binary_little_and_big_endian_agree() {
        let a = parse_bytes(&ascii()).unwrap();
        check(&a);
        assert_eq!(parse_bytes(&binary(false)).unwrap(), a);
        assert_eq!(parse_bytes(&binary(true)).unwrap(), a);
    }

    #[test]
    fn unknown_element_is_skipped_and_float_indices_rejected() {
        let mut s = String::from(
            "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\n\
             property float z\nelement edge 1\nproperty int a\nproperty int b\n\
             element face 1\nproperty list uchar uchar vertex_index\nend_header\n\
             0 0 0\n1 0 0\n0 1 0\n9 9\n3 0 1 2\n",
        );
        assert_eq!(parse_bytes(s.as_bytes()).unwrap().triangles.len(), 1);
        s = s.replace("3 0 1 2", "3 0 1 2.5");
        assert!(parse_bytes(s.as_bytes()).is_err());
    }

    #[test]
    fn errors_name_problem_and_fix() {
        let bin = binary(false);
        let truncated = &bin[..bin.len() - 3];
        for bad in [
            &b"solid x"[..],
            b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nend_header\n1\n",
            b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\n",
            truncated,
        ] {
            let e = parse_bytes(bad).unwrap_err().to_string();
            assert!(e.contains(';') || e.contains("export") || e.contains("import"), "{e}");
        }
    }

    #[test]
    fn cancellation_stops_the_parse() {
        let flag = AtomicBool::new(true);
        let mut s = String::from(
            "ply\nformat ascii 1.0\nelement vertex 5000\nproperty float x\nproperty float y\nproperty float z\nend_header\n",
        );
        for i in 0..5000 {
            s.push_str(&format!("{i} 0 0\n"));
        }
        assert_eq!(
            parse_bytes_cancelable(s.as_bytes(), &flag),
            Err(MeshFileError::Cancelled)
        );
    }
}
