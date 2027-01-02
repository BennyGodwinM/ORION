//! Reads a time directory's result field files (`U`, `p`, `k`, `epsilon`), each in OpenFOAM's
//! ASCII `internalField` format — `uniform <value>;` or `nonuniform List<scalar|vector>\nN\n(...)\n;`.
//! TOR-05-jOrfkkV / TOR-05-NdYX1ws.

use crate::foam_files::{self, Cursor, Format};
use crate::poly_mesh::{find_count_and_list_body, strip_comments};
use crate::PostProcessingError;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldValue {
    Scalar(f64),
    Vector([f64; 3]),
}

/// A field's `internalField`. A per-cell list is kept as one typed vector (8 bytes per scalar,
/// 24 per vector) rather than a list of tagged values (32 bytes each), so a field of many
/// millions of cells (PST-16) takes a quarter to three quarters of the memory.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldData {
    Uniform(FieldValue),
    /// One scalar per cell.
    Scalars(Vec<f64>),
    /// One vector per cell.
    Vectors(Vec<[f64; 3]>),
}

impl FieldData {
    pub fn value_at(&self, cell_index: usize) -> Option<FieldValue> {
        match self {
            FieldData::Uniform(v) => Some(*v),
            FieldData::Scalars(values) => values.get(cell_index).map(|v| FieldValue::Scalar(*v)),
            FieldData::Vectors(values) => values.get(cell_index).map(|v| FieldValue::Vector(*v)),
        }
    }

    /// The number of per-cell values; `None` for a uniform field (it has one value for any
    /// number of cells).
    pub fn count(&self) -> Option<usize> {
        match self {
            FieldData::Uniform(_) => None,
            FieldData::Scalars(values) => Some(values.len()),
            FieldData::Vectors(values) => Some(values.len()),
        }
    }

    /// A per-cell field from tagged values, scalar or vector by the first one; a value of the
    /// other kind is left out (callers build lists of one kind).
    pub fn from_values(values: impl IntoIterator<Item = FieldValue>) -> FieldData {
        let mut values = values.into_iter().peekable();
        if matches!(values.peek(), Some(FieldValue::Vector(_))) {
            FieldData::Vectors(
                values
                    .filter_map(|v| match v {
                        FieldValue::Vector(v) => Some(v),
                        FieldValue::Scalar(_) => None,
                    })
                    .collect(),
            )
        } else {
            FieldData::Scalars(
                values
                    .filter_map(|v| match v {
                        FieldValue::Scalar(v) => Some(v),
                        FieldValue::Vector(_) => None,
                    })
                    .collect(),
            )
        }
    }
}

fn parse_value(text: &str) -> Result<FieldValue, PostProcessingError> {
    let text = text.trim();
    if let Some(inner) = text.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let coords: Vec<f64> = inner
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if coords.len() != 3 {
            return Err(PostProcessingError::Incomplete);
        }
        Ok(FieldValue::Vector([coords[0], coords[1], coords[2]]))
    } else {
        text.parse::<f64>()
            .map(FieldValue::Scalar)
            .map_err(|_| PostProcessingError::Incomplete)
    }
}

pub fn parse_field_file(text: &str) -> Result<FieldData, PostProcessingError> {
    if let Some(parsed) = parse_nonuniform_fast(text) {
        return parsed;
    }
    let cleaned = strip_comments(text);
    let idx = cleaned
        .find("internalField")
        .ok_or(PostProcessingError::Incomplete)?;
    let rest = cleaned[idx + "internalField".len()..].trim_start();

    if let Some(after) = rest.strip_prefix("uniform") {
        let value_text = after
            .trim_start()
            .split(';')
            .next()
            .ok_or(PostProcessingError::Incomplete)?;
        return Ok(FieldData::Uniform(parse_value(value_text)?));
    }
    if let Some(after) = rest.strip_prefix("nonuniform") {
        let (count, body) =
            find_count_and_list_body(after).ok_or(PostProcessingError::Incomplete)?;
        let mut values = Vec::new();
        for line in body.lines() {
            values.push(parse_value(line)?);
        }
        if values.len() != count {
            return Err(PostProcessingError::Incomplete);
        }
        let vectors = values
            .iter()
            .filter(|v| matches!(v, FieldValue::Vector(_)))
            .count();
        if vectors != 0 && vectors != values.len() {
            return Err(PostProcessingError::Incomplete);
        }
        return Ok(FieldData::from_values(values));
    }
    Err(PostProcessingError::Incomplete)
}

/// PST-16: the `internalField nonuniform List<scalar|vector> N ( ... )` entry read straight from
/// `text` — no copy of the file, no list of lines — so a field of millions of cells takes only
/// its own values' memory (and a fraction of the time). `None` whenever the text is not a plain
/// complete typed list this reader is sure of (a comment inside it, a missing list type, a
/// one-line list of 10 or fewer values, a wrong count, a cut-off or unreadable list): the
/// general reader then takes it and gives the answer or the error.
fn parse_nonuniform_fast(text: &str) -> Option<Result<FieldData, PostProcessingError>> {
    let key = text.find("internalField")?;
    let line_start = text[..key].rfind('\n').map_or(0, |i| i + 1);
    if text[line_start..key].contains("//") {
        return None;
    }
    let mut rest = text[key + "internalField".len()..].trim_start();
    rest = rest.strip_prefix("nonuniform")?.trim_start();
    let (vector, after_type) = if let Some(r) = rest.strip_prefix("List<scalar>") {
        (false, r)
    } else {
        (true, rest.strip_prefix("List<vector>")?)
    };
    let after_type = after_type.trim_start();
    let digits = after_type.bytes().take_while(u8::is_ascii_digit).count();
    let count: usize = after_type[..digits].parse().ok()?;
    let body = after_type[digits..].trim_start().strip_prefix('(')?;
    // A one-line list (`4(1 2 3 4)`) is the general reader's.
    if digits == 0 || !after_type[digits..].starts_with(|c: char| c.is_ascii_whitespace()) {
        return None;
    }
    let bytes = body.as_bytes();
    let mut at = 0;
    let n = bytes.len();
    let skip_blank = |at: &mut usize| {
        while *at < n && bytes[*at].is_ascii_whitespace() {
            *at += 1;
        }
    };
    // The token ending at the next blank or bracket.
    let token = |at: &mut usize| -> Option<f64> {
        let start = *at;
        while *at < n && !bytes[*at].is_ascii_whitespace() && bytes[*at] != b')' {
            if bytes[*at] == b'/' || bytes[*at] == b'(' {
                return None;
            }
            *at += 1;
        }
        body[start..*at].parse().ok()
    };
    if vector {
        let mut values: Vec<[f64; 3]> = Vec::with_capacity(count.min(1 << 28));
        loop {
            skip_blank(&mut at);
            if at >= n {
                return None;
            }
            if bytes[at] == b')' {
                break;
            }
            if bytes[at] != b'(' {
                return None;
            }
            at += 1;
            let mut v = [0.0; 3];
            for c in &mut v {
                skip_blank(&mut at);
                *c = token(&mut at)?;
            }
            skip_blank(&mut at);
            if at >= n || bytes[at] != b')' {
                return None;
            }
            at += 1;
            values.push(v);
        }
        if values.len() != count {
            return None;
        }
        Some(Ok(FieldData::Vectors(values)))
    } else {
        let mut values: Vec<f64> = Vec::with_capacity(count.min(1 << 28));
        loop {
            skip_blank(&mut at);
            if at >= n {
                return None;
            }
            if bytes[at] == b')' {
                break;
            }
            values.push(token(&mut at)?);
        }
        if values.len() != count {
            return None;
        }
        Some(Ok(FieldData::Scalars(values)))
    }
}

/// TOR-05-jOrfkkV: "the final time directory" is whichever numerically-named subdirectory
/// sorts highest — parsed as `f64` so both integer (`"1000"`) and decimal (`"0.015"`) time
/// names sort correctly; `constant`/`system`/non-numeric directories are skipped.
pub fn find_latest_time_dir(case_dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(f64, PathBuf)> = None;
    for entry in std::fs::read_dir(case_dir).ok()?.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name();
        let Ok(time) = name.to_string_lossy().parse::<f64>() else {
            continue;
        };
        if best.as_ref().is_none_or(|(best_time, _)| time > *best_time) {
            best = Some((time, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultFields {
    pub fields: BTreeMap<String, FieldData>,
    /// Each field's unit label, from its own `dimensions [...]` entry (`unit_label`). A field
    /// file with no `dimensions` entry is labelled `UNITS_UNKNOWN` — named, never guessed.
    pub units: BTreeMap<String, String>,
    /// MON-14: every other file in the time directory that OpenFOAM wrote but that cannot be
    /// shown as a cell field, with why (a face field, a tensor field, a file that does not
    /// read or does not match the mesh) — named on screen, never silently left out.
    pub skipped: BTreeMap<String, String>,
}

/// The unit label of a field whose file carries no `dimensions` entry.
pub const UNITS_UNKNOWN: ui_text::Text =
    ui_text::text!("post_processing.field_reader.units_unknown");

/// TOR-05-NdYX1ws: the fields every solver family this project drives (incompressible and
/// compressible RANS/LES) always writes — a time directory missing either is still being
/// written (or was never finished), so it is `Incomplete`, never shown half-read.
pub const REQUIRED_FIELDS: [&str; 2] = ["U", "p"];
/// Fields read when present: turbulence (laminar cases have none), and, for compressible
/// cases, temperature, density and a written Mach number (NUM-17 checks them).
// not-ui-text: field name
pub const OPTIONAL_FIELDS: [&str; 6] = ["k", "epsilon", "omega", "T", "rho", "Ma"];

impl ResultFields {
    /// MON-14: moves every field beyond `REQUIRED_FIELDS` and `OPTIONAL_FIELDS` whose value
    /// count is not the mesh's cell count into `skipped`, so one odd extra file (a function
    /// object's output on another mesh) does not stop the case from loading.
    pub fn set_aside_mismatched_extras(&mut self, cell_count: usize) {
        let mismatched: Vec<(String, usize)> = self
            .fields
            .iter()
            .filter(|(name, _)| !is_known_field(name))
            .filter_map(|(name, data)| match data.count() {
                Some(count) if count != cell_count => Some((name.clone(), count)),
                _ => None,
            })
            .collect();
        for (name, count) in mismatched {
            self.fields.remove(&name);
            self.units.remove(&name);
            self.skipped.insert(
                name,
                ui_text::tr!(
                    "post_processing.field_reader.it_holds_values_but_the_mesh",
                    count = count,
                    cell_count = cell_count
                ),
            );
        }
    }

    /// Every field's per-cell scalar values, `None` if the field is absent, not scalar, or has
    /// fewer than `cell_count` values. A copy; `scalar_slice` borrows where it can.
    pub fn scalar_values(&self, name: &str, cell_count: usize) -> Option<Vec<f64>> {
        self.scalar_slice(name, cell_count).map(Cow::into_owned)
    }

    /// As `scalar_values`, but a field read from file is borrowed, not copied (PST-16: a
    /// copy of a 15-million-cell field is 125 MB for each look at it).
    pub fn scalar_slice(&self, name: &str, cell_count: usize) -> Option<Cow<'_, [f64]>> {
        match self.fields.get(name)? {
            FieldData::Uniform(FieldValue::Scalar(v)) => Some(Cow::Owned(vec![*v; cell_count])),
            FieldData::Scalars(values) => values.get(..cell_count).map(Cow::Borrowed),
            _ => None,
        }
    }

    /// Every field's per-cell vector values, `None` if the field is absent, not a vector, or has
    /// fewer than `cell_count` values. A copy; `vector_slice` borrows where it can.
    pub fn vector_values(&self, name: &str, cell_count: usize) -> Option<Vec<[f64; 3]>> {
        self.vector_slice(name, cell_count).map(Cow::into_owned)
    }

    /// As `vector_values`, but a field read from file is borrowed, not copied.
    pub fn vector_slice(&self, name: &str, cell_count: usize) -> Option<Cow<'_, [[f64; 3]]>> {
        match self.fields.get(name)? {
            FieldData::Uniform(FieldValue::Vector(v)) => Some(Cow::Owned(vec![*v; cell_count])),
            FieldData::Vectors(values) => values.get(..cell_count).map(Cow::Borrowed),
            _ => None,
        }
    }

    /// The unit label `name` was read with.
    pub fn unit(&self, name: &str) -> &str {
        self.units
            .get(name)
            .map(String::as_str)
            .unwrap_or(UNITS_UNKNOWN.get())
    }

    /// TOR-05-NdYX1ws: a non-uniform field whose list length differs from the mesh's cell
    /// count, `U` that is not a vector field, or `p` that is not a scalar field, is `Incomplete`
    /// — never padded, truncated, or zero-filled downstream. Issue #151: the error names the
    /// field file in `time_dir` (`1000/p`) and says how many entries it holds.
    pub fn validate_against_cell_count(
        &self,
        cell_count: usize,
        time_dir: &Path,
    ) -> Result<(), PostProcessingError> {
        let mismatch = |name: &str, detail: String| {
            PostProcessingError::from(
                foam_files::FileProblem::new(foam_files::FileErrorKind::Mismatched, detail)
                    .for_file(&time_dir.join(name)),
            )
        };
        for (name, data) in &self.fields {
            if let Some(count) = data.count() {
                if count != cell_count {
                    return Err(mismatch(
                        name,
                        ui_text::tr!(
                            "post_processing.field_reader.it_holds_values_but_the_mesh",
                            count = count,
                            cell_count = cell_count
                        ),
                    ));
                }
            }
        }
        if self.vector_slice("U", cell_count).is_none() {
            return Err(mismatch(
                "U",
                ui_text::tr!("post_processing.field_reader.it_is_not_a_vector_field").into(),
            ));
        }
        if self.scalar_slice("p", cell_count).is_none() {
            return Err(mismatch(
                "p",
                ui_text::tr!("post_processing.field_reader.it_is_not_a_scalar_field").into(),
            ));
        }
        Ok(())
    }
}

/// Parses a field file's `dimensions [M L T Θ N I J];` entry (5- or 7-exponent form).
pub fn parse_dimensions(text: &str) -> Option<[f64; 7]> {
    let cleaned = strip_comments(text);
    let idx = cleaned.find("dimensions")?;
    let rest = &cleaned[idx + "dimensions".len()..];
    let open = rest.find('[')?;
    let close = rest.find(']')?;
    if close < open {
        return None;
    }
    let exps: Vec<f64> = rest[open + 1..close]
        .split_whitespace()
        .map(|s| s.parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    if exps.len() != 5 && exps.len() != 7 {
        return None;
    }
    let mut out = [0.0; 7];
    out[..exps.len()].copy_from_slice(&exps);
    Some(out)
}

/// A human unit label for an OpenFOAM dimension set: the common ones by name (`Pa`, `m/s`,
/// kinematic `m²/s²`, …), anything else spelled out in SI base units. Dimensionless is `""`.
pub fn unit_label(dims: [f64; 7]) -> String {
    const NAMED: [([f64; 3], &str); 8] = [
        ([0.0, 0.0, 0.0], ""),
        ([0.0, 1.0, -1.0], "m/s"),
        // not-ui-text: unit symbol
        ([1.0, -1.0, -2.0], "Pa"),
        ([0.0, 2.0, -2.0], "m²/s²"),
        ([0.0, 2.0, -1.0], "m²/s"),
        ([0.0, 2.0, -3.0], "m²/s³"),
        ([0.0, 0.0, -1.0], "1/s"),
        ([1.0, -3.0, 0.0], "kg/m³"),
    ];
    if dims[3..].iter().all(|e| *e == 0.0) {
        if let Some((_, label)) = NAMED.iter().find(|(mlt, _)| mlt[..] == dims[..3]) {
            return label.to_string();
        }
    }
    let names = ["kg", "m", "s", "K", "mol", "A", "cd"];
    dims.iter()
        .zip(names)
        .filter(|(e, _)| **e != 0.0)
        .map(|(e, name)| {
            if *e == 1.0 {
                name.to_string()
            } else {
                format!("{name}^{e}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Issue #153: one result field file, in `format ascii;` or `format binary;`: its `internalField`
/// and its `dimensions` (when it has them). A binary file is decoded as OpenFOAM writes it
/// (`foam_files`): `uniform` values are still text, and a `nonuniform List<scalar|vector>` is its
/// count, `(`, raw scalars in the header's `arch` size, `)`. Whatever follows `internalField` (the
/// `boundaryField`) is not read.
pub fn read_field_file(path: &Path) -> Result<(FieldData, Option<[f64; 7]>), PostProcessingError> {
    read_field_file_inner(path).map_err(|e| {
        foam_files::name_incomplete(
            e,
            path,
            ui_text::tr!("post_processing.field_reader.its_internalfield_ends_early_or_holds"),
        )
    })
}

/// PST-16: an ASCII field file larger than this is read in chunks, never held whole in memory.
const STREAM_ABOVE_BYTES: u64 = 32 * 1024 * 1024;
const STREAM_CHUNK_BYTES: usize = 4 * 1024 * 1024;

/// PST-16: a large ASCII `nonuniform List<scalar|vector>` field read in `chunk`-byte pieces, so
/// the memory used is the values and one chunk, not the whole file text. `None` whenever the
/// file is not a plain complete typed block list it is sure of (binary, a comment inside, wrong
/// count, cut off): the whole-file reader then takes it and gives the answer or the error.
fn stream_ascii_field(path: &Path, chunk: usize) -> Option<(FieldData, Option<[f64; 7]>)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    // The header, the dimensions and the list's opening are all in the first 64 KB.
    let mut head = vec![0u8; 65_536];
    let mut filled = 0;
    while filled < head.len() {
        let n = file.read(&mut head[filled..]).ok()?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    head.truncate(filled);
    let header = foam_files::parse_header(&head).ok()?;
    if !matches!(header.format, Format::Ascii) {
        return None;
    }
    // Cut at a character boundary: only the part before the list matters.
    let text = std::str::from_utf8(&head[..head.iter().rposition(|b| b.is_ascii())? + 1]).ok()?;
    let key = text.find("internalField")?;
    let line_start = text[..key].rfind('\n').map_or(0, |i| i + 1);
    if text[line_start..key].contains("//") {
        return None;
    }
    let dimensions = parse_dimensions(&text[..key]);
    let mut rest = text[key + "internalField".len()..].trim_start();
    rest = rest.strip_prefix("nonuniform")?.trim_start();
    let (vector, after_type) = match rest.strip_prefix("List<scalar>") {
        Some(r) => (false, r),
        None => (true, rest.strip_prefix("List<vector>")?),
    };
    let after_type = after_type.trim_start();
    let digits = after_type.bytes().take_while(u8::is_ascii_digit).count();
    let count: usize = after_type[..digits].parse().ok()?;
    let after_count = &after_type[digits..];
    if digits == 0 || !after_count.starts_with(|c: char| c.is_ascii_whitespace()) {
        return None;
    }
    let body = after_count.trim_start().strip_prefix('(')?;
    // Where the list's first value starts in the file.
    let body_start = text.len() - body.len();

    let mut scalars: Vec<f64> = Vec::new();
    let mut vectors: Vec<[f64; 3]> = Vec::new();
    if vector {
        vectors.reserve_exact(count.min(1 << 28));
    } else {
        scalars.reserve_exact(count.min(1 << 28));
    }
    // The tokenizer carries a partly read token across chunks.
    let mut pending: Vec<u8> = head[body_start..].to_vec();
    let mut depth = 0usize;
    let mut comp = 0usize;
    let mut current = [0.0f64; 3];
    let mut finished = false;
    let mut buf = vec![0u8; chunk.max(1)];
    let mut eof = false;
    while !finished {
        // Tokens of `pending` that end before its last byte (or all of it at the end of file).
        let mut at = 0;
        let n = pending.len();
        while at < n {
            let b = pending[at];
            if b.is_ascii_whitespace() {
                at += 1;
                continue;
            }
            if b == b'/' {
                return None;
            }
            if b == b'(' {
                if !vector || depth != 0 {
                    return None;
                }
                depth = 1;
                comp = 0;
                at += 1;
                continue;
            }
            if b == b')' {
                if vector && depth == 1 {
                    if comp != 3 {
                        return None;
                    }
                    vectors.push(current);
                    depth = 0;
                    at += 1;
                    continue;
                }
                if depth != 0 {
                    return None;
                }
                finished = true;
                break;
            }
            // A number: it must end inside `pending`, or the file must have ended.
            let start = at;
            while at < n
                && !pending[at].is_ascii_whitespace()
                && pending[at] != b')'
                && pending[at] != b'('
            {
                if pending[at] == b'/' {
                    return None;
                }
                at += 1;
            }
            if at == n && !eof {
                at = start; // maybe cut by the chunk end: read more first
                break;
            }
            let value: f64 = std::str::from_utf8(&pending[start..at])
                .ok()?
                .parse()
                .ok()?;
            if vector {
                if depth != 1 || comp >= 3 {
                    return None;
                }
                current[comp] = value;
                comp += 1;
            } else {
                scalars.push(value);
            }
        }
        pending.drain(..at);
        if finished {
            break;
        }
        if eof {
            return None; // the list never closed: cut off
        }
        let read = file.read(&mut buf).ok()?;
        if read == 0 {
            eof = true;
        } else {
            pending.extend_from_slice(&buf[..read]);
        }
    }
    let data = if vector {
        (vectors.len() == count).then_some(FieldData::Vectors(vectors))?
    } else {
        (scalars.len() == count).then_some(FieldData::Scalars(scalars))?
    };
    Some((data, dimensions))
}

fn read_field_file_inner(
    path: &Path,
) -> Result<(FieldData, Option<[f64; 7]>), PostProcessingError> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > STREAM_ABOVE_BYTES) {
        if let Some(read) = stream_ascii_field(path, STREAM_CHUNK_BYTES) {
            return Ok(read);
        }
    }
    // PST-16: a large binary file's list is decoded straight from the file in pieces; its raw
    // bytes are never held whole. Anything the first 64 KB do not settle goes the whole-file way.
    if let Some(read) = stream_binary_field(path) {
        return read;
    }
    let bytes = foam_files::read_bytes(path)?;
    let header = foam_files::parse_header(&bytes).map_err(|p| p.for_file(path))?;
    match header.format {
        Format::Ascii => {
            let text = foam_files::text_of(&bytes).map_err(|p| p.for_file(path))?;
            // `dimensions` comes before `internalField`: reading only that part keeps a huge
            // field's text from being copied for it (PST-16).
            let head = &text[..text.find("internalField").unwrap_or(text.len())];
            let dimensions = parse_dimensions(head).or_else(|| parse_dimensions(text));
            Ok((parse_field_file(text)?, dimensions))
        }
        Format::Binary {
            scalar_bytes,
            big_endian,
            ..
        } => parse_binary_field(path, &bytes, header.end, scalar_bytes, big_endian),
    }
}

/// A field file's values and its `dimensions`, or why it cannot be read.
type FieldRead = Result<(FieldData, Option<[f64; 7]>), PostProcessingError>;

/// What a binary field file's text before its list says.
enum BinaryFieldStart {
    Uniform(FieldValue, Option<[f64; 7]>),
    /// A `nonuniform List<scalar|vector>`: components per entry, where its count starts.
    List {
        components: usize,
        pos: usize,
        dimensions: Option<[f64; 7]>,
    },
}

fn binary_field_start(
    path: &Path,
    bytes: &[u8],
    start: usize,
) -> Result<BinaryFieldStart, PostProcessingError> {
    const KEY: &[u8] = b"internalField";
    let idx = foam_files::find(&bytes[start..], KEY)
        .map(|i| start + i)
        .ok_or(PostProcessingError::Incomplete)?;
    let dimensions = parse_dimensions(&String::from_utf8_lossy(&bytes[start..idx]));
    let mut cursor = Cursor {
        bytes,
        pos: idx + KEY.len(),
    };
    cursor.skip_blank();
    let rest = &bytes[cursor.pos..];
    if let Some(after) = rest.strip_prefix(b"uniform") {
        let end = foam_files::find(after, b";").ok_or(PostProcessingError::Incomplete)?;
        let value = parse_value(&String::from_utf8_lossy(&after[..end]))?;
        return Ok(BinaryFieldStart::Uniform(value, dimensions));
    }
    if !rest.starts_with(b"nonuniform") {
        return Err(PostProcessingError::Incomplete);
    }
    cursor.pos += b"nonuniform".len();
    cursor.skip_blank();
    let word_end = bytes[cursor.pos..]
        .iter()
        .position(|b| b.is_ascii_whitespace())
        .ok_or(PostProcessingError::Incomplete)?;
    let word = String::from_utf8_lossy(&bytes[cursor.pos..cursor.pos + word_end]).into_owned();
    cursor.pos += word_end;
    let components = match word.as_str() {
        "List<scalar>" => 1,
        "List<vector>" => 3,
        other => {
            return Err(foam_files::FileProblem::unsupported(ui_text::tr!(
                "post_processing.field_reader.it_holds_a_binary_list_which",
                other = other
            ))
            .for_file(path)
            .into());
        }
    };
    Ok(BinaryFieldStart::List {
        components,
        pos: cursor.pos,
        dimensions,
    })
}

/// PST-16: a binary field file larger than its first 64 KB whose header and list type are in
/// those 64 KB, decoded from the file in pieces. `None` when the whole-file reader should take
/// it (a small file, ascii, a uniform field, or a start the head does not settle).
fn stream_binary_field(path: &Path) -> Option<FieldRead> {
    let (head, len) = foam_files::read_head(path).ok()?;
    if len <= head.len() as u64 {
        return None;
    }
    let header = foam_files::parse_header(&head).ok()?;
    let Format::Binary {
        scalar_bytes,
        big_endian,
        ..
    } = header.format
    else {
        return None;
    };
    let (components, pos, dimensions) = match binary_field_start(path, &head, header.end).ok()? {
        BinaryFieldStart::List {
            components,
            pos,
            dimensions,
        } => (components, pos, dimensions),
        BinaryFieldStart::Uniform(..) => return None,
    };
    let read = || -> Result<FieldData, foam_files::FileProblem> {
        let entry = components * scalar_bytes;
        let mut stream = foam_files::ListStream::open(path, pos)?;
        let count = stream.list_start(entry)?;
        let value = |chunk: &[u8]| foam_files::decode_scalar(chunk, big_endian);
        if components == 1 {
            let mut values = Vec::with_capacity(count);
            stream.entries(count, entry, |e| {
                values.push(value(e));
                Ok(())
            })?;
            Ok(FieldData::Scalars(values))
        } else {
            let mut values = Vec::with_capacity(count);
            stream.entries(count, entry, |e| {
                values.push([
                    value(&e[..scalar_bytes]),
                    value(&e[scalar_bytes..2 * scalar_bytes]),
                    value(&e[2 * scalar_bytes..]),
                ]);
                Ok(())
            })?;
            Ok(FieldData::Vectors(values))
        }
    };
    Some(
        read()
            .map(|data| (data, dimensions))
            .map_err(|p| p.for_file(path).into()),
    )
}

fn parse_binary_field(
    path: &Path,
    bytes: &[u8],
    start: usize,
    scalar_bytes: usize,
    big_endian: bool,
) -> Result<(FieldData, Option<[f64; 7]>), PostProcessingError> {
    let (components, pos, dimensions) = match binary_field_start(path, bytes, start)? {
        BinaryFieldStart::Uniform(value, dimensions) => {
            return Ok((FieldData::Uniform(value), dimensions));
        }
        BinaryFieldStart::List {
            components,
            pos,
            dimensions,
        } => (components, pos, dimensions),
    };
    let mut cursor = Cursor { bytes, pos };
    let data = cursor
        .list(components * scalar_bytes)
        .map_err(|p| p.for_file(path))?;
    let value = |chunk: &[u8]| foam_files::decode_scalar(chunk, big_endian);
    let entries = data.chunks_exact(components * scalar_bytes);
    let values = if components == 1 {
        FieldData::Scalars(entries.map(value).collect())
    } else {
        FieldData::Vectors(
            entries
                .map(|entry| {
                    [
                        value(&entry[..scalar_bytes]),
                        value(&entry[scalar_bytes..2 * scalar_bytes]),
                        value(&entry[2 * scalar_bytes..]),
                    ]
                })
                .collect(),
        )
    };
    Ok((values, dimensions))
}

fn is_known_field(name: &str) -> bool {
    REQUIRED_FIELDS.contains(&name) || OPTIONAL_FIELDS.contains(&name)
}

/// MON-14: the `class` of an OpenFOAM file, read from its first 4 KB, or `None` when the file
/// has no `FoamFile` header there (not an OpenFOAM data file).
fn header_class(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut head = Vec::with_capacity(4096);
    std::fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_end(&mut head)
        .ok()?;
    foam_files::parse_header(&head).ok().map(|h| h.class)
}

/// MON-14: why a written file of `class` is not offered as a cell field, or `None` when it is
/// one (`volScalarField`, `volVectorField`).
fn unshown_class_reason(class: &str) -> Option<String> {
    match class {
        "volScalarField" | "volVectorField" => None,
        // F10 (full-app test): said in the user's terms, not as the OpenFOAM class name.
        c if c.starts_with("surface") => {
            Some(ui_text::tr!("post_processing.field_reader.a_face_field_not_a_cell").to_string())
        }
        c if c.starts_with("point") => Some(ui_text::tr!(
            "post_processing.field_reader.a_point_field_orion_colours_by",
            c = c
        )),
        c if c.starts_with("vol") => Some(ui_text::tr!(
            "post_processing.field_reader.a_orion_colours_by_scalar_and",
            c = c
        )),
        c => Some(ui_text::tr!(
            "post_processing.field_reader.not_a_field",
            c = c
        )),
    }
}

/// MON-14: every other field the solver wrote into `time_dir` (beyond the known names), read
/// when it is a cell scalar or vector field, otherwise named in `skipped` with why.
fn read_other_fields(time_dir: &Path, result: &mut ResultFields) {
    let Ok(entries) = std::fs::read_dir(time_dir) else {
        return;
    };
    let mut names: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let backup = name.ends_with(".gz") || name.ends_with(".orig") || name.ends_with('~');
            (!backup && !is_known_field(&name)).then(|| (name, e.path()))
        })
        .collect();
    names.sort();
    for (name, path) in names {
        let Some(class) = header_class(&path) else {
            continue;
        };
        if let Some(reason) = unshown_class_reason(&class) {
            result.skipped.insert(name, reason);
            continue;
        }
        match read_field_file(&path) {
            Ok((data, dimensions)) => {
                result.fields.insert(name.clone(), data);
                let unit = dimensions
                    .map(unit_label)
                    .unwrap_or_else(|| UNITS_UNKNOWN.to_string());
                result.units.insert(name, unit);
            }
            Err(e) => {
                let detail = match e {
                    PostProcessingError::File(f) => f.detail,
                    PostProcessingError::Incomplete => {
                        ui_text::tr!("post_processing.field_reader.it_ends_early").to_string()
                    }
                };
                result.skipped.insert(
                    name,
                    ui_text::tr!(
                        "post_processing.field_reader.it_could_not_be_read",
                        detail = detail
                    ),
                );
            }
        }
    }
}

/// TOR-05-NdYX1ws: a missing `U` or `p` (`REQUIRED_FIELDS`), or any present field file that
/// fails to parse (a truncated mid-write file), is `PostProcessingError::Incomplete` — never a
/// panic, per the risk register's warning about reading solver output while it's still being
/// written. `k`/`epsilon` are read when present.
pub fn read_result_fields(time_dir: &Path) -> Result<ResultFields, PostProcessingError> {
    let mut result = ResultFields::default();
    let mut present: Vec<(&str, PathBuf)> = Vec::new();
    for name in REQUIRED_FIELDS.iter().chain(OPTIONAL_FIELDS.iter()) {
        let path = time_dir.join(name);
        if !path.exists() {
            if let Some(error) = foam_files::compressed_sibling(&path) {
                return Err(error.into());
            }
            if REQUIRED_FIELDS.contains(name) {
                return Err(foam_files::FileProblem::new(
                    foam_files::FileErrorKind::Incomplete,
                    ui_text::tr!("post_processing.field_reader.the_file_is_not_in_the"),
                )
                .for_file(&path)
                .into());
            }
            continue;
        }
        present.push((name, path));
    }
    // PST-16: the files are read side by side; the first failure in listing order is the one
    // reported, as when they were read one after another.
    let read: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = present
            .iter()
            .map(|(_, path)| scope.spawn(|| read_field_file(path)))
            .collect();
        handles.into_iter().map(|h| h.join()).collect()
    });
    for ((name, _), outcome) in present.iter().zip(read) {
        let (data, dimensions) = outcome.unwrap_or_else(|p| std::panic::resume_unwind(p))?;
        result.fields.insert(name.to_string(), data);
        let unit = dimensions
            .map(unit_label)
            .unwrap_or_else(|| UNITS_UNKNOWN.to_string());
        result.units.insert(name.to_string(), unit);
    }
    read_other_fields(time_dir, &mut result);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "orion-post-processing-test-{label}-{}-{n}",
            std::process::id()
        ))
    }

    const P_UNIFORM: &str = "\
FoamFile
{
    class volScalarField;
    object p;
}
internalField   uniform 0;
";

    const P_NONUNIFORM: &str = "\
FoamFile
{
    class volScalarField;
    object p;
}
internalField   nonuniform List<scalar>
3
(
-142.3
10.0
5.5
)
;
";

    const U_NONUNIFORM: &str = "\
FoamFile
{
    class volVectorField;
    object U;
}
internalField   nonuniform List<vector>
2
(
(18.1 0.2 -0.4)
(0 0 0)
)
;
";

    #[test]
    fn test_parse_field_file_uniform_scalar() {
        let data = parse_field_file(P_UNIFORM).unwrap();
        assert_eq!(data.value_at(0), Some(FieldValue::Scalar(0.0)));
        assert_eq!(data.value_at(50), Some(FieldValue::Scalar(0.0)));
    }

    #[test]
    fn test_parse_field_file_nonuniform_scalar() {
        let data = parse_field_file(P_NONUNIFORM).unwrap();
        assert_eq!(data.value_at(0), Some(FieldValue::Scalar(-142.3)));
        assert_eq!(data.value_at(2), Some(FieldValue::Scalar(5.5)));
        assert_eq!(data.value_at(3), None);
    }

    #[test]
    fn test_parse_field_file_nonuniform_vector() {
        let data = parse_field_file(U_NONUNIFORM).unwrap();
        assert_eq!(
            data.value_at(0),
            Some(FieldValue::Vector([18.1, 0.2, -0.4]))
        );
    }

    /// TOR-05-jOrfkkV: a hand-written fixture case (standing in for "run from a plain WSL
    /// terminal, not through the application") is readable with no app-specific metadata.
    #[test]
    fn test_read_result_fields_from_a_hand_written_fixture_case() {
        let case_dir = unique_dir("external-case");
        let time_dir = case_dir.join("1000");
        std::fs::create_dir_all(&time_dir).unwrap();
        std::fs::write(time_dir.join("p"), P_NONUNIFORM).unwrap();
        std::fs::write(time_dir.join("U"), U_NONUNIFORM).unwrap();
        std::fs::create_dir_all(case_dir.join("0")).unwrap();

        let latest = find_latest_time_dir(&case_dir).unwrap();
        assert_eq!(latest, time_dir);

        let fields = read_result_fields(&latest).unwrap();
        assert_eq!(
            fields.fields.get("p").unwrap().value_at(0),
            Some(FieldValue::Scalar(-142.3))
        );
        assert_eq!(
            fields.fields.get("U").unwrap().value_at(0),
            Some(FieldValue::Vector([18.1, 0.2, -0.4]))
        );

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    fn assert_missing_field(result: Result<ResultFields, PostProcessingError>, file: &str) {
        match result {
            Err(PostProcessingError::File(e)) => {
                assert_eq!(e.kind, foam_files::FileErrorKind::Incomplete);
                assert_eq!(e.file, file);
            }
            other => panic!("a named incomplete error, got {other:?}"),
        }
    }

    /// TOR-05-NdYX1ws: a time directory with a truncated field file is Incomplete, not a crash.
    #[test]
    fn test_incomplete_time_directory_is_reported_not_crashed() {
        let case_dir = unique_dir("incomplete-case");
        let time_dir = case_dir.join("500");
        std::fs::create_dir_all(&time_dir).unwrap();
        // Truncated mid-write: opens the nonuniform list but never closes it.
        std::fs::write(
            time_dir.join("p"),
            "internalField nonuniform List<scalar>\n3\n(\n-142.3\n",
        )
        .unwrap();

        let result = read_result_fields(&time_dir);
        assert_missing_field(result, "500/U");

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// TOR-05-NdYX1ws: a time directory holding `p` but not yet `U` is still being written —
    /// `Incomplete`, not a half-populated result.
    #[test]
    fn test_time_directory_missing_u_is_incomplete() {
        let case_dir = unique_dir("p-only");
        let time_dir = case_dir.join("1000");
        std::fs::create_dir_all(&time_dir).unwrap();
        std::fs::write(time_dir.join("p"), P_NONUNIFORM).unwrap();

        assert_missing_field(read_result_fields(&time_dir), "1000/U");

        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// OpenFOAM writes a field of 10 or fewer values on one line; it must parse, and must not
    /// be passed over for a multi-line `value` list further down in `boundaryField`.
    #[test]
    fn test_single_line_nonuniform_fields_parse() {
        let text = "FoamFile\n{\n    class volScalarField;\n}\ndimensions [0 2 -2 0 0 0 0];\n\ninternalField   nonuniform List<scalar> 4(1 2.5 -3e-2 4);\n\nboundaryField\n{\n    outlet\n    {\n        type calculated;\n        value nonuniform List<scalar>\n12\n(\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n)\n;\n    }\n}\n";
        match parse_field_file(text).expect("one-line field") {
            FieldData::Scalars(values) => assert_eq!(values.len(), 4),
            other => panic!("expected 4 values, got {other:?}"),
        }
        let vectors = "internalField nonuniform List<vector> 2((1 0 0) (0 1 0));\n";
        match parse_field_file(vectors).expect("one-line vector field") {
            FieldData::Vectors(values) => assert_eq!(values[1], [0.0, 1.0, 0.0]),
            other => panic!("expected 2 vectors, got {other:?}"),
        }
    }

    /// PST-16: a long block list takes the direct reader; it gives the same values as the
    /// general one (here a field with a comment inside, which only the general one reads) and
    /// the same errors for a wrong count, a truncated list or a value that is not a number.
    #[test]
    fn test_pst_16_block_lists_read_directly_with_the_same_results_and_errors() {
        let head = "FoamFile\n{\n    class volScalarField;\n}\ndimensions [0 2 -2 0 0 0 0];\n\n";
        let tail = "\n;\n\nboundaryField\n{\n    walls { type zeroGradient; }\n}\n";
        let scalars = format!(
            "{head}internalField   nonuniform List<scalar>\n12\n(\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n-1.5e-3\n){tail}"
        );
        let want: Vec<f64> = (1..=11).map(f64::from).chain([-1.5e-3]).collect();
        assert_eq!(
            parse_field_file(&scalars).unwrap(),
            FieldData::Scalars(want.clone())
        );
        // The same list with a comment in it is read by the general reader, to the same values.
        let commented = scalars.replace("\n6\n", "\n6 // six\n");
        assert_eq!(
            parse_field_file(&commented).unwrap(),
            FieldData::Scalars(want)
        );
        let vectors = format!(
            "{head}internalField   nonuniform List<vector>\n11\n(\n{}\n){tail}",
            (0..11)
                .map(|i| format!("({i} 0.5 -1e-2)"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        match parse_field_file(&vectors).unwrap() {
            FieldData::Vectors(v) => {
                assert_eq!(v.len(), 11);
                assert_eq!(v[7], [7.0, 0.5, -1e-2]);
            }
            other => panic!("expected vectors, got {other:?}"),
        }
        // A count that is not the list's length, a list cut off before its ")" and a word where
        // a number should be are all `Incomplete`.
        let wrong_count = scalars.replace("\n12\n", "\n13\n");
        assert!(matches!(
            parse_field_file(&wrong_count),
            Err(PostProcessingError::Incomplete)
        ));
        let cut = scalars.split("\n)").next().unwrap().to_string();
        assert!(matches!(
            parse_field_file(&cut),
            Err(PostProcessingError::Incomplete)
        ));
        let word = scalars.replace("\n6\n", "\nsix\n");
        assert!(matches!(
            parse_field_file(&word),
            Err(PostProcessingError::Incomplete)
        ));
        let short_vector = vectors.replace("(3 0.5 -1e-2)", "(3 0.5)");
        assert!(matches!(
            parse_field_file(&short_vector),
            Err(PostProcessingError::Incomplete)
        ));
    }

    /// PST-16: the chunked reader of a large field gives the same values as the whole-file
    /// reader however the file falls into chunks (a token cut by a chunk end included), and
    /// leaves a binary, commented, mis-counted or cut-off file to the whole-file reader.
    #[test]
    fn test_pst_16_streamed_fields_equal_the_whole_file_reader() {
        let dir = unique_dir("pst16-stream");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let head = |class: &str| {
            format!("FoamFile\n{{\n    format ascii;\n    class {class};\n}}\ndimensions [0 2 -2 0 0 0 0];\n\n")
        };
        let tail = "\n;\n\nboundaryField\n{\n    walls { type zeroGradient; }\n}\n";
        let scalars = format!(
            "{}internalField   nonuniform List<scalar>\n12\n(\n{}\n){tail}",
            head("volScalarField"),
            (0..12)
                .map(|i| format!("{}.25e-{}", i + 1, i % 3))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let vectors = format!(
            "{}internalField   nonuniform List<vector>\n11\n(\n{}\n){tail}",
            head("volVectorField"),
            (0..11)
                .map(|i| format!("({i} -0.5e-2 {}.125)", i * 3))
                .collect::<Vec<_>>()
                .join("\n")
        );
        for (name, text) in [("p", &scalars), ("U", &vectors)] {
            let path = write(name, text);
            let want = parse_field_file(text).unwrap();
            for chunk in [1, 2, 3, 7, 16, 4096] {
                let (got, dims) = stream_ascii_field(&path, chunk)
                    .unwrap_or_else(|| panic!("{name} chunk {chunk} fell back"));
                assert_eq!(got, want, "{name} chunk {chunk}");
                assert_eq!(dims, Some([0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]));
            }
        }
        let bad = [
            ("commented", scalars.replace("\n6.25", " // six\n6.25")),
            ("count", scalars.replace("\n12\n", "\n13\n")),
            ("cut", scalars.split("\n)").next().unwrap().to_string()),
            ("word", scalars.replace("\n6.25e-2", "\nsix")),
            (
                "short vector",
                vectors.replace("(3 -0.5e-2 9.125)", "(3 -0.5e-2)"),
            ),
            ("binary", scalars.replace("format ascii", "format binary")),
        ];
        for (name, text) in bad {
            let path = write(name, &text);
            assert!(
                stream_ascii_field(&path, 5).is_none(),
                "{name} was streamed"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A field list shorter than the mesh's cell count, or a `U` written as scalars, is
    /// `Incomplete` — never zero-filled downstream.
    #[test]
    fn test_validate_against_cell_count_rejects_short_lists_and_mistyped_fields() {
        let mut fields = ResultFields::default();
        fields.fields.insert(
            "p".to_string(),
            parse_field_file(P_NONUNIFORM).unwrap(), // 3 values
        );
        fields.fields.insert(
            "U".to_string(),
            FieldData::Uniform(FieldValue::Vector([1.0, 0.0, 0.0])),
        );
        let time = Path::new(r"C:\Users\someone\case").join("1000");
        let time = time.as_path();
        assert_eq!(fields.validate_against_cell_count(3, time), Ok(()));
        let named = |result: Result<(), PostProcessingError>| match result {
            Err(PostProcessingError::File(e)) => {
                assert_eq!(e.kind, foam_files::FileErrorKind::Mismatched);
                e
            }
            other => panic!("a named file error, got {other:?}"),
        };
        let error = named(fields.validate_against_cell_count(4, time));
        assert_eq!(error.file, "1000/p");
        assert!(
            error.detail.contains("3 values but the mesh has 4 cells"),
            "{error}"
        );
        fields
            .fields
            .insert("U".to_string(), FieldData::Uniform(FieldValue::Scalar(1.0)));
        let error = named(fields.validate_against_cell_count(3, time));
        assert_eq!(error.file, "1000/U");
        assert!(!error.to_string().contains("someone"), "{error}");
    }

    #[test]
    fn test_units_come_from_each_fields_dimensions_entry() {
        assert_eq!(
            parse_dimensions("dimensions      [1 -1 -2 0 0 0 0];"),
            Some([1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0])
        );
        assert_eq!(unit_label([1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0]), "Pa");
        assert_eq!(unit_label([0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]), "m/s");
        assert_eq!(unit_label([0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]), "m²/s²");
        assert_eq!(unit_label([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]), "K");
        assert_eq!(parse_dimensions(P_UNIFORM), None);

        let case_dir = unique_dir("units");
        let time_dir = case_dir.join("1");
        std::fs::create_dir_all(&time_dir).unwrap();
        std::fs::write(
            time_dir.join("p"),
            P_UNIFORM.replace(
                "internalField",
                "dimensions [1 -1 -2 0 0 0 0];\ninternalField",
            ),
        )
        .unwrap();
        std::fs::write(time_dir.join("U"), U_NONUNIFORM).unwrap();
        let fields = read_result_fields(&time_dir).unwrap();
        assert_eq!(fields.unit("p"), "Pa");
        assert_eq!(fields.unit("U"), UNITS_UNKNOWN);
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    /// A binary field file as OpenFOAM writes it: the header, the ascii `dimensions` and
    /// `internalField` words, then the raw list; the `boundaryField` after it is not read.
    fn binary_field(class: &str, arch: Option<&str>, internal: &[u8], dims: &str) -> Vec<u8> {
        let arch = arch.map_or(String::new(), |a| format!("    arch        \"{a}\";\n"));
        let mut out = format!(
            "FoamFile\n{{\n    version     2.0;\n    format      binary;\n{arch}    class       \
             {class};\n    object      x;\n}}\n\ndimensions      {dims};\n\ninternalField   "
        )
        .into_bytes();
        out.extend(internal);
        out.extend(b"\n\nboundaryField\n{\n    walls\n    {\n        type fixedValue;\n    }\n}\n");
        out
    }

    /// PST-16: a binary field file larger than the header window is decoded from the file in
    /// pieces and reads exactly as it would whole: scalars and vectors, 32-bit big-endian, with
    /// its dimensions, and a cut-off list is `Incomplete`.
    #[test]
    fn test_pst_16_large_binary_fields_stream_to_the_same_values() {
        let dir = unique_dir("binary-fields-large");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let n = 12_000usize;
        let mut vectors = format!("nonuniform List<vector> \n{n}\n(").into_bytes();
        for i in 0..n {
            for c in 0..3 {
                vectors.extend(((i * 3 + c) as f64 * 0.25).to_le_bytes());
            }
        }
        vectors.extend(b")\n;");
        let bytes = binary_field("volVectorField", None, &vectors, "[0 1 -1 0 0 0 0]");
        assert!(bytes.len() > foam_files::HEAD_BYTES);
        let path = write("U", &bytes);
        assert!(
            stream_binary_field(&path).is_some(),
            "takes the streamed path"
        );
        let (data, dims) = read_field_file(&path).unwrap();
        assert_eq!(dims, Some([0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]));
        let FieldData::Vectors(values) = data else {
            panic!("not vectors");
        };
        assert_eq!(values.len(), n);
        assert_eq!(
            values[n - 1],
            [
                (n * 3 - 3) as f64 * 0.25,
                (n * 3 - 2) as f64 * 0.25,
                (n * 3 - 1) as f64 * 0.25
            ]
        );

        // 32-bit big-endian scalars.
        let n = 30_000usize;
        let mut scalars = format!("nonuniform List<scalar> \n{n}\n(").into_bytes();
        for i in 0..n {
            scalars.extend((i as f32 * 0.5).to_be_bytes());
        }
        scalars.extend(b")\n;");
        let bytes = binary_field(
            "volScalarField",
            Some("MSB;label=32;scalar=32"),
            &scalars,
            "[0 2 -2 0 0 0 0]",
        );
        let (data, _) = read_field_file(&write("p", &bytes)).unwrap();
        let FieldData::Scalars(values) = data else {
            panic!("not scalars");
        };
        assert_eq!((values.len(), values[n - 1]), (n, (n - 1) as f64 * 0.5));

        // Cut off inside the list.
        let mut cut = binary_field("volScalarField", None, &scalars, "[0 2 -2 0 0 0 0]");
        let at = cut.len() - 40_000;
        cut.truncate(at);
        assert!(read_field_file(&write("p-cut", &cut)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #153: binary `nonuniform` scalar and vector lists (OpenFOAM 11's header has no
    /// `arch`), 32-bit scalars, big-endian, and a `uniform` value under a binary header read back
    /// with their dimensions.
    #[test]
    fn test_issue_153_binary_field_files_read_in_every_layout() {
        let dir = unique_dir("binary-fields");
        std::fs::create_dir_all(&dir).unwrap();
        let read = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            read_field_file(&path)
        };
        let mut scalars = b"nonuniform List<scalar> \n3\n(".to_vec();
        for v in [-142.3f64, 10.0, 5.5] {
            scalars.extend(v.to_le_bytes());
        }
        scalars.extend(b")\n;");
        let (data, dims) = read(
            "p-of11",
            &binary_field("volScalarField", None, &scalars, "[0 2 -2 0 0 0 0]"),
        )
        .unwrap();
        assert_eq!(
            data,
            FieldData::from_values(vec![
                FieldValue::Scalar(-142.3),
                FieldValue::Scalar(10.0),
                FieldValue::Scalar(5.5)
            ])
        );
        assert_eq!(dims, Some([0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]));

        let mut vectors = b"nonuniform List<vector> \n2\n(".to_vec();
        for v in [1.0f64, 2.0, 3.0, -4.0, 0.5, 6.0] {
            vectors.extend(v.to_le_bytes());
        }
        vectors.extend(b")\n;");
        let (data, _) = read(
            "U-v2406",
            &binary_field(
                "volVectorField",
                Some("LSB;label=32;scalar=64"),
                &vectors,
                "[0 1 -1 0 0 0 0]",
            ),
        )
        .unwrap();
        assert_eq!(
            data,
            FieldData::from_values(vec![
                FieldValue::Vector([1.0, 2.0, 3.0]),
                FieldValue::Vector([-4.0, 0.5, 6.0])
            ])
        );

        let mut single = b"nonuniform List<scalar> \n2\n(".to_vec();
        for v in [0.25f32, -8.0] {
            single.extend(v.to_be_bytes());
        }
        single.extend(b")\n;");
        let (data, _) = read(
            "p-msb-32",
            &binary_field(
                "volScalarField",
                Some("MSB;label=32;scalar=32"),
                &single,
                "[0 2 -2 0 0 0 0]",
            ),
        )
        .unwrap();
        assert_eq!(
            data,
            FieldData::from_values(vec![FieldValue::Scalar(0.25), FieldValue::Scalar(-8.0)])
        );

        let (data, _) = read(
            "U-uniform",
            &binary_field(
                "volVectorField",
                None,
                b"uniform (1 0 0);",
                "[0 1 -1 0 0 0 0]",
            ),
        )
        .unwrap();
        assert_eq!(
            data,
            FieldData::Uniform(FieldValue::Vector([1.0, 0.0, 0.0]))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #153: what cannot be read is named, never guessed: a binary list of a type this
    /// reader does not know, and a truncated binary list (a file still being written).
    #[test]
    fn test_issue_153_unreadable_binary_fields_are_named_or_incomplete() {
        let dir = unique_dir("binary-fields-bad");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("T");
        let mut tensors = b"nonuniform List<symmTensor> \n1\n(".to_vec();
        tensors.extend([0u8; 48]);
        tensors.extend(b")\n;");
        std::fs::write(
            &path,
            binary_field("volSymmTensorField", None, &tensors, "[0 0 0 0 0 0 0]"),
        )
        .unwrap();
        match read_field_file(&path) {
            Err(PostProcessingError::File(error)) => {
                let message = error.to_string();
                assert!(message.contains("List<symmTensor>"), "{message}");
                assert!(message.contains("writeFormat ascii"), "{message}");
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }

        let mut cut = b"nonuniform List<scalar> \n5\n(".to_vec();
        cut.extend(1.0f64.to_le_bytes());
        // Five values declared, one present, and the file ends there (still being written).
        let full = binary_field("volScalarField", None, &cut, "[0 0 0 0 0 0 0]");
        let cut_end = full.windows(cut.len()).position(|w| w == cut).unwrap() + cut.len();
        std::fs::write(&path, &full[..cut_end]).unwrap();
        match read_field_file(&path) {
            Err(PostProcessingError::File(error)) => {
                assert_eq!(error.kind, foam_files::FileErrorKind::Incomplete);
            }
            other => panic!("expected an incomplete file, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #153: a result field that exists only as `p.gz` is refused with the named
    /// compressed error, even for an optional field, never skipped as absent.
    #[test]
    fn test_issue_153_compressed_result_field_is_refused() {
        let case_dir = unique_dir("gz-field");
        let time_dir = case_dir.join("100");
        std::fs::create_dir_all(&time_dir).unwrap();
        std::fs::write(time_dir.join("p"), P_UNIFORM).unwrap();
        std::fs::write(time_dir.join("U"), U_NONUNIFORM).unwrap();
        std::fs::write(time_dir.join("k.gz"), [0x1f, 0x8b]).unwrap();
        match read_result_fields(&time_dir) {
            Err(PostProcessingError::File(error)) => {
                let message = error.to_string();
                assert!(message.starts_with("100/k: "), "{message}");
                assert!(message.contains("compressed .gz file"), "{message}");
                assert!(message.contains("writeCompression off"), "{message}");
            }
            other => panic!("expected the compressed refusal, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&case_dir);
    }

    fn field_text(class: &str, object: &str, body: &str) -> String {
        format!(
            "FoamFile\n{{\n    version 2.0;\n    format ascii;\n    class {class};\n    object {object};\n}}\ndimensions [0 2 -1 0 0 0 0];\n{body}\n"
        )
    }

    /// MON-14: every cell scalar/vector field the solver wrote is read, whatever its name; a
    /// face, point or tensor field is named in `skipped` with why; backups and non-OpenFOAM
    /// files are not variables and are neither.
    #[test]
    fn test_mon_14_every_written_cell_field_is_read_and_the_rest_named() {
        let dir = unique_dir("mon14");
        std::fs::create_dir_all(&dir).unwrap();
        let scalars = "internalField nonuniform List<scalar>\n3\n(\n1\n2\n3\n)\n;";
        let vectors =
            "internalField nonuniform List<vector>\n3\n(\n(1 0 0)\n(0 1 0)\n(0 0 1)\n)\n;";
        let write = |name: &str, class: &str, body: &str| {
            std::fs::write(dir.join(name), field_text(class, name, body)).unwrap();
        };
        write("p", "volScalarField", scalars);
        write("U", "volVectorField", vectors);
        write("nut", "volScalarField", scalars);
        write("vorticity", "volVectorField", vectors);
        write("phi", "surfaceScalarField", "internalField uniform 0;");
        write(
            "gradU",
            "volTensorField",
            "internalField uniform (0 0 0 0 0 0 0 0 0);",
        );
        write(
            "pointDisplacement",
            "pointVectorField",
            "internalField uniform (0 0 0);",
        );
        write("p.orig", "volScalarField", scalars);
        std::fs::write(dir.join("notes.txt"), "not an OpenFOAM file").unwrap();
        std::fs::create_dir_all(dir.join("uniform")).unwrap();

        let mut fields = read_result_fields(&dir).unwrap();
        let names: Vec<&str> = fields.fields.keys().map(String::as_str).collect();
        assert_eq!(names, vec!["U", "nut", "p", "vorticity"]);
        assert_eq!(fields.unit("nut"), "m²/s");
        let skipped: Vec<&str> = fields.skipped.keys().map(String::as_str).collect();
        assert_eq!(skipped, vec!["gradU", "phi", "pointDisplacement"]);
        assert!(fields.skipped["phi"].contains("flux through the cell faces"));
        assert!(fields.skipped["gradU"].contains("volTensorField"));

        // An extra field on another mesh is set aside, not a load failure.
        fields.set_aside_mismatched_extras(4);
        assert!(!fields.fields.contains_key("nut"));
        assert!(fields.skipped["nut"].contains("3 values but the mesh has 4 cells"));
        assert!(
            fields.fields.contains_key("p"),
            "known fields stay for validation"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
