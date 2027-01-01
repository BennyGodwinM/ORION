//! Reads the OpenFOAM mesh list files (`points`, `faces`, `owner`, `neighbour`, and the
//! `sets/*` ORION highlights failed cells from) in either `format ascii;` or
//! `format binary;`. Issue #112: the readers were ascii-only, so a case written with
//! `writeFormat binary` stopped the failed-cell highlight with "stream did not contain valid
//! UTF-8".
//!
//! An ascii file goes to the existing text parsers unchanged. A binary file is decoded as
//! OpenFOAM writes it: after the `FoamFile` header and any comments, a list is its entry count
//! in ascii, `(`, the raw entries, and `)`. The entry sizes come from the header's
//! `arch "LSB;label=32;scalar=64"` entry (OpenFOAM 11 omits it, which means 32-bit labels and
//! 64-bit scalars, little-endian). `points` is a list of three scalars per entry. `faces` is a
//! `faceCompactList`: the `N + 1` face offsets, then every face's point labels. Anything this
//! reader does not know (a compressed `.gz` file, another class) is refused with a message that
//! names the file and what to do, never guessed at.
//!
//! The `sets/*` files are the exception: real OpenFOAM v2406 and OpenFOAM 11 write them as ascii
//! lists even under `writeFormat binary`, so the meshing crate reads them as text with
//! `read_checked_text`, whatever the header says. (This module lives in the post-processing crate
//! because the meshing crate depends on it, and both read the same OpenFOAM mesh files.)
//!
//! **Errors are typed (issue #151).** Every reader returns a [`FileError`]: a [`FileErrorKind`]
//! (what is wrong, for the caller to act on), the file named *relative to the case*
//! (`constant/polyMesh/points`, `1000/p`, never an absolute path), the cause, and the next action.
//! Callers match on the kind, never on message text.

use std::path::{Component, Path};

/// What is wrong with a mesh or result file. Callers decide on this, never on message text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileErrorKind {
    /// The file could not be opened or read.
    Unreadable,
    /// The file exists only as a `.gz` copy, which ORION does not read.
    Compressed,
    /// The file has no `FoamFile` header, is not text where it should be, or holds an impossible
    /// value: damaged, or not an OpenFOAM file.
    Damaged,
    /// A list ends before its declared entries: OpenFOAM is probably still writing the file.
    Incomplete,
    /// Issue #151 review: the file reads fine but does not match the mesh (a value count that is
    /// not the cell count, a field of the wrong type). Waiting does not fix it, unlike `Incomplete`.
    Mismatched,
    /// A layout this reader does not know (a binary list type, a bit width).
    Unsupported,
}

impl FileErrorKind {
    /// The next action for this kind of problem.
    pub fn action(self) -> &'static str {
        match self {
            FileErrorKind::Unreadable => {
                ui_text::tr!("post_processing.foam_files.check_that_the_file_exists_and")
            }
            FileErrorKind::Compressed => {
                ui_text::tr!("post_processing.foam_files.expand_the_compressed_files_run_monitor")
            }
            FileErrorKind::Damaged => {
                ui_text::tr!("post_processing.foam_files.the_file_is_damaged_or_is")
            }
            FileErrorKind::Incomplete => {
                ui_text::tr!("post_processing.foam_files.openfoam_may_still_be_writing_it")
            }
            FileErrorKind::Mismatched => {
                ui_text::tr!("post_processing.foam_files.the_result_fields_do_not_match")
            }
            FileErrorKind::Unsupported => {
                ui_text::tr!("post_processing.foam_files.set_writeformat_ascii_in_system")
            }
        }
    }
}

/// A problem found while reading one file, before the file is named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileProblem {
    pub kind: FileErrorKind,
    pub detail: String,
}

impl FileProblem {
    pub(crate) fn new(kind: FileErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// A layout ORION does not read.
    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::new(FileErrorKind::Unsupported, detail)
    }

    /// The same problem, naming the case-relative file `path` is.
    pub fn for_file(self, path: &Path) -> FileError {
        FileError {
            kind: self.kind,
            file: case_relative(path),
            detail: self.detail,
        }
    }
}

impl std::fmt::Display for FileProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

/// A file ORION could not read: what is wrong, which file (relative to the case), why, and
/// what to do. Never carries an absolute path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub kind: FileErrorKind,
    /// The file relative to the case: `constant/polyMesh/points`, `1000/p`, `system/controlDict`.
    pub file: String,
    /// The cause, without the file name or the next action.
    pub detail: String,
}

impl FileError {
    /// The file and the cause: `constant/polyMesh/owner: the list declares 5 entries …`.
    pub fn problem(&self) -> String {
        format!("{}: {}", self.file, self.detail)
    }
}

impl std::fmt::Display for FileError {
    /// The problem and the next action, as the screens show it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. {}.", self.problem(), self.kind.action())
    }
}

/// `path` relative to the case: `constant/polyMesh/sets/skewFaces`, `system/controlDict`,
/// `<time>/<field>` for a result field, or just the file name. Never an absolute path, and never
/// a folder above the case: a case that sits under a folder called `system` or `constant`
/// (`C:\system\wing\log.txt`) is not read as `system/wing/log.txt` — a `constant` or `system`
/// folder is the case's own only when what follows it is a known OpenFOAM layout.
pub fn case_relative(path: &Path) -> String {
    let parts_of = |p: &Path| -> Vec<String> {
        p.components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    };
    // The case is the nearest folder above the file that holds `system/controlDict`: everything
    // below it is the case-relative path (`processor0/constant/polyMesh/points`,
    // `constant/<region>/polyMesh/owner`, `0.orig/p`), whatever the folders are called.
    for ancestor in path.ancestors().skip(1) {
        if ancestor.join("system").join("controlDict").is_file() {
            if let Ok(relative) = path.strip_prefix(ancestor) {
                let parts = parts_of(relative);
                if !parts.is_empty() {
                    return parts.join("/");
                }
            }
        }
    }
    // The case is not on disk (or the file is outside it): read the layout from the names.
    let parts = parts_of(path);
    let is_time = |s: &str| s.parse::<f64>().is_ok() || s == "0.orig";
    let is_processor = |s: &str| {
        s.strip_prefix("processor")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    // `processorN/` in front of a case folder belongs to the case.
    let with_processor = |i: usize| -> usize {
        if i > 0 && is_processor(&parts[i - 1]) {
            i - 1
        } else {
            i
        }
    };
    if parts.len() >= 2 && is_time(&parts[parts.len() - 2]) {
        let i = with_processor(parts.len() - 2);
        return parts[i..].join("/");
    }
    if let Some(i) = parts.iter().rposition(|p| p == "constant" || p == "system") {
        let after = &parts[i + 1..];
        // A `constant` folder holds the mesh (`polyMesh`, or `<region>/polyMesh`), the
        // surfaces and the feature edges ORION names files in.
        let in_constant = |d: &str| {
            [
                "polyMesh",
                "triSurface",
                "extendedFeatureEdgeMesh",
                "geometry",
            ]
            .contains(&d)
        };
        let own = if parts[i] == "system" {
            after.len() == 1
        } else {
            after.len() == 1
                || after.first().is_some_and(|d| in_constant(d))
                || after.get(1).is_some_and(|d| in_constant(d))
        };
        if own {
            return parts[with_processor(i)..].join("/");
        }
    }
    parts.last().cloned().unwrap_or_default()
}

/// A parser's untyped `Incomplete` named for `path` (relative to the case) with `detail`; any
/// other error passes through.
pub(crate) fn name_incomplete(
    error: crate::PostProcessingError,
    path: &Path,
    detail: &str,
) -> crate::PostProcessingError {
    match error {
        crate::PostProcessingError::Incomplete => {
            FileProblem::new(FileErrorKind::Incomplete, detail)
                .for_file(path)
                .into()
        }
        other => other,
    }
}

/// How a file's numbers are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Ascii,
    Binary {
        label_bytes: usize,
        scalar_bytes: usize,
        big_endian: bool,
    },
}

/// The `FoamFile` header: how the data after it is stored, its class, and where it ends.
pub(crate) struct Header {
    pub(crate) format: Format,
    pub(crate) class: String,
    /// The offset just past the header's closing `}`.
    pub(crate) end: usize,
}

/// The header's entries (`key   value;`), split at `;` or a line end outside quotes, so several
/// entries may share a line and a quoted value (`arch "LSB;label=32;scalar=64";`) stays whole.
fn header_entries(header: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in header.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.push(c);
            }
            ';' | '\n' if !quoted => {
                entries.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    entries.push(current);
    entries
}

/// The value of header entry `key` (`key   value;`), without quotes.
fn header_value(header: &str, key: &str) -> Option<String> {
    header_entries(header).into_iter().find_map(|entry| {
        let rest = entry.trim().strip_prefix(key)?;
        // The key must be a whole word.
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        Some(rest.trim().trim_matches('"').to_string())
    })
}

pub(crate) fn parse_header(bytes: &[u8]) -> Result<Header, FileProblem> {
    // No silent fallback: a file with no header is not an OpenFOAM file this reader knows, so it
    // is named, not guessed to be ascii.
    let Some(start) = find(bytes, b"FoamFile") else {
        return Err(FileProblem::new(
            FileErrorKind::Damaged,
            "it has no FoamFile header, so it is not an OpenFOAM file (or it was truncated or \
             overwritten)",
        ));
    };
    let damaged = |detail: &str| FileProblem::new(FileErrorKind::Damaged, detail);
    let open = find(&bytes[start..], b"{")
        .map(|i| start + i)
        .ok_or_else(|| damaged("its FoamFile header has no '{'"))?;
    // The header's own closing brace is the first `}` that is not inside a quoted entry.
    let mut close = None;
    let mut quoted = false;
    for (i, &b) in bytes[open + 1..].iter().enumerate() {
        match b {
            b'"' => quoted = !quoted,
            b'}' if !quoted => {
                close = Some(open + 1 + i);
                break;
            }
            _ => {}
        }
    }
    let close = close.ok_or_else(|| damaged("its FoamFile header is not closed"))?;
    let text = String::from_utf8_lossy(&bytes[open + 1..close]).into_owned();
    let class = header_value(&text, "class").unwrap_or_default();
    let format = match header_value(&text, "format").as_deref() {
        Some("binary") => {
            let (mut label_bytes, mut scalar_bytes, mut big_endian) = (4, 8, false);
            if let Some(arch) = header_value(&text, "arch") {
                for part in arch.split(';') {
                    match part.trim() {
                        "LSB" => big_endian = false,
                        "MSB" => big_endian = true,
                        p => {
                            if let Some(n) = p.strip_prefix("label=") {
                                label_bytes = bits_to_bytes(n, "label")?;
                            } else if let Some(n) = p.strip_prefix("scalar=") {
                                scalar_bytes = bits_to_bytes(n, "scalar")?;
                            }
                        }
                    }
                }
            }
            Format::Binary {
                label_bytes,
                scalar_bytes,
                big_endian,
            }
        }
        Some("ascii") | None => Format::Ascii,
        Some(other) => {
            return Err(FileProblem::new(
                FileErrorKind::Unsupported,
                ui_text::tr!(
                    "post_processing.foam_files.it_has_the_unknown_format",
                    other = other
                ),
            ))
        }
    };
    Ok(Header {
        format,
        class,
        end: close + 1,
    })
}

fn bits_to_bytes(bits: &str, what: &str) -> Result<usize, FileProblem> {
    match bits.trim() {
        "32" => Ok(4),
        "64" => Ok(8),
        other => Err(FileProblem::new(
            FileErrorKind::Unsupported,
            ui_text::tr!(
                "post_processing.foam_files.it_stores_its_as_bits_which",
                what = what,
                other = other
            ),
        )),
    }
}

pub(crate) fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// A read position in the binary body.
pub(crate) struct Cursor<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) pos: usize,
}

impl Cursor<'_> {
    /// Skips whitespace and `//` / `/* */` comments (the banner and rule lines between the
    /// header and the data).
    pub(crate) fn skip_blank(&mut self) {
        loop {
            while self
                .bytes
                .get(self.pos)
                .is_some_and(u8::is_ascii_whitespace)
            {
                self.pos += 1;
            }
            let rest = &self.bytes[self.pos..];
            if rest.starts_with(b"//") {
                self.pos += find(rest, b"\n").map_or(rest.len(), |i| i + 1);
            } else if rest.starts_with(b"/*") {
                self.pos += find(rest, b"*/").map_or(rest.len(), |i| i + 2);
            } else {
                return;
            }
        }
    }

    fn expect(&mut self, byte: u8, what: &str) -> Result<(), FileProblem> {
        self.skip_blank();
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            Ok(())
        } else {
            // A list cut off before its `(` or `)` is a file still being written; a wrong
            // character where one belongs is a damaged file.
            let kind = if self.pos >= self.bytes.len() {
                FileErrorKind::Incomplete
            } else {
                FileErrorKind::Damaged
            };
            Err(FileProblem::new(
                kind,
                ui_text::tr!(
                    "post_processing.foam_files.the_list_has_no",
                    char = byte as char,
                    what = what
                ),
            ))
        }
    }

    /// One list: its ascii entry count, `(`, `count * entry_bytes` raw bytes, `)`.
    pub(crate) fn list(&mut self, entry_bytes: usize) -> Result<&[u8], FileProblem> {
        self.skip_blank();
        let digits = self.bytes[self.pos..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let count: usize = std::str::from_utf8(&self.bytes[self.pos..self.pos + digits])
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| {
                FileProblem::new(
                    FileErrorKind::Damaged,
                    ui_text::tr!("post_processing.foam_files.the_list_does_not_start_with"),
                )
            })?;
        self.pos += digits;
        self.expect(b'(', "after its count")?;
        // The count is checked against what is left before anything is sized from it.
        let size = count
            .checked_mul(entry_bytes)
            .filter(|size| *size <= self.bytes.len() - self.pos)
            .ok_or_else(|| {
                FileProblem::new(
                    FileErrorKind::Incomplete,
                    ui_text::tr!(
                        "post_processing.foam_files.the_list_declares_entries_but_the",
                        count = count
                    ),
                )
            })?;
        let data = &self.bytes[self.pos..self.pos + size];
        self.pos += size;
        self.expect(b')', "after its entries")?;
        Ok(data)
    }
}

/// `path.gz` exists but `path` does not: ORION reads no compressed OpenFOAM file. `None`
/// when there is no such `.gz` sibling.
pub(crate) fn compressed_sibling(path: &Path) -> Option<FileError> {
    let gz = path.with_file_name(format!(
        "{}.gz",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("")
    ));
    (!path.exists() && gz.is_file()).then(|| {
        FileProblem::new(
            FileErrorKind::Compressed,
            ui_text::tr!("post_processing.foam_files.it_exists_only_as_a_compressed"),
        )
        .for_file(path)
    })
}

/// The file's bytes. A read failure names the cause (the OS error text, which carries no path).
pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>, FileError> {
    std::fs::read(path).map_err(|e| {
        compressed_sibling(path).unwrap_or_else(|| {
            FileProblem::new(
                FileErrorKind::Unreadable,
                ui_text::tr!("post_processing.foam_files.it_could_not_be_read", e = e),
            )
            .for_file(path)
        })
    })
}

/// PST-16: how much of a binary file's start is read to find its header (and, for a field, the
/// start of its list) before the list is streamed.
pub(crate) const HEAD_BYTES: usize = 64 * 1024;
/// PST-16: a streamed list is read in pieces of about this many bytes.
const STREAM_PIECE_BYTES: usize = if cfg!(test) { 4096 } else { 4 * 1024 * 1024 };

/// The first `HEAD_BYTES` of `path` and the file's length.
pub(crate) fn read_head(path: &Path) -> Result<(Vec<u8>, u64), FileError> {
    use std::io::Read;
    let unreadable = |e: std::io::Error| {
        compressed_sibling(path).unwrap_or_else(|| {
            FileProblem::new(
                FileErrorKind::Unreadable,
                ui_text::tr!("post_processing.foam_files.it_could_not_be_read", e = e),
            )
            .for_file(path)
        })
    };
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let len = file.metadata().map_err(unreadable)?.len();
    let mut head = Vec::new();
    file.take(HEAD_BYTES as u64)
        .read_to_end(&mut head)
        .map_err(unreadable)?;
    Ok((head, len))
}

/// PST-16: binary lists read from the file in pieces, so a list of many millions of entries is
/// held once (decoded) and never also as the file's raw bytes. Behaves like `Cursor` on the
/// whole file: the same blank/comment skipping, and the same `Incomplete` (cut off) and
/// `Damaged` (wrong character) errors.
pub(crate) struct ListStream {
    reader: std::io::BufReader<std::fs::File>,
    len: u64,
    pos: u64,
}

impl ListStream {
    /// Opens `path` positioned at byte `start` (after the header or a field's list type).
    pub(crate) fn open(path: &Path, start: usize) -> Result<Self, FileProblem> {
        use std::io::Seek;
        let unreadable = |e: std::io::Error| {
            FileProblem::new(
                FileErrorKind::Unreadable,
                ui_text::tr!("post_processing.foam_files.it_could_not_be_read", e = e),
            )
        };
        let mut file = std::fs::File::open(path).map_err(unreadable)?;
        let len = file.metadata().map_err(unreadable)?.len();
        file.seek(std::io::SeekFrom::Start(start as u64))
            .map_err(unreadable)?;
        Ok(Self {
            reader: std::io::BufReader::with_capacity(1 << 16, file),
            len,
            pos: start as u64,
        })
    }

    fn peek(&mut self) -> Result<Option<u8>, FileProblem> {
        use std::io::BufRead;
        self.reader
            .fill_buf()
            .map(|b| b.first().copied())
            .map_err(|e| {
                FileProblem::new(
                    FileErrorKind::Unreadable,
                    ui_text::tr!("post_processing.foam_files.it_could_not_be_read", e = e),
                )
            })
    }

    fn bump(&mut self) {
        use std::io::BufRead;
        self.reader.consume(1);
        self.pos += 1;
    }

    /// Skips whitespace and `//` / `/* */` comments, like `Cursor::skip_blank`.
    fn skip_blank(&mut self) -> Result<(), FileProblem> {
        while let Some(b) = self.peek()? {
            if b.is_ascii_whitespace() {
                self.bump();
            } else if b == b'/' {
                self.bump();
                match self.peek()? {
                    Some(b'/') => {
                        while let Some(c) = self.peek()? {
                            self.bump();
                            if c == b'\n' {
                                break;
                            }
                        }
                    }
                    Some(b'*') => {
                        self.bump();
                        let mut previous = 0u8;
                        while let Some(c) = self.peek()? {
                            self.bump();
                            if previous == b'*' && c == b'/' {
                                break;
                            }
                            previous = c;
                        }
                    }
                    // A lone '/': not blank; the caller's expectation then fails on it.
                    _ => return Ok(()),
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    fn expect(&mut self, byte: u8, what: &str) -> Result<(), FileProblem> {
        self.skip_blank()?;
        match self.peek()? {
            Some(b) if b == byte => {
                self.bump();
                Ok(())
            }
            found => Err(FileProblem::new(
                if found.is_none() {
                    FileErrorKind::Incomplete
                } else {
                    FileErrorKind::Damaged
                },
                ui_text::tr!(
                    "post_processing.foam_files.the_list_has_no",
                    char = byte as char,
                    what = what
                ),
            )),
        }
    }

    /// A list's entry count and its `(`; the count is checked against what is left of the file
    /// before anything is sized from it.
    pub(crate) fn list_start(&mut self, entry_bytes: usize) -> Result<usize, FileProblem> {
        self.skip_blank()?;
        let mut digits = String::new();
        while let Some(b) = self.peek()? {
            if !b.is_ascii_digit() {
                break;
            }
            digits.push(b as char);
            self.bump();
        }
        let count: usize = digits.parse().map_err(|_| {
            FileProblem::new(
                FileErrorKind::Damaged,
                ui_text::tr!("post_processing.foam_files.the_list_does_not_start_with"),
            )
        })?;
        self.expect(b'(', "after its count")?;
        count
            .checked_mul(entry_bytes)
            .filter(|size| (*size as u64) <= self.len.saturating_sub(self.pos))
            .ok_or_else(|| {
                FileProblem::new(
                    FileErrorKind::Incomplete,
                    ui_text::tr!(
                        "post_processing.foam_files.the_list_declares_entries_but_the",
                        count = count
                    ),
                )
            })?;
        Ok(count)
    }

    /// The next `count` entries (as checked by `list_start`), each handed to `each` as its raw
    /// bytes, then the list's `)`.
    pub(crate) fn entries(
        &mut self,
        count: usize,
        entry_bytes: usize,
        mut each: impl FnMut(&[u8]) -> Result<(), FileProblem>,
    ) -> Result<(), FileProblem> {
        use std::io::Read;
        let per_piece = (STREAM_PIECE_BYTES / entry_bytes.max(1)).max(1);
        let mut buffer = vec![0u8; per_piece.min(count) * entry_bytes];
        let mut left = count;
        while left > 0 {
            let take = left.min(per_piece);
            let piece = &mut buffer[..take * entry_bytes];
            self.reader.read_exact(piece).map_err(|e| {
                FileProblem::new(
                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                        FileErrorKind::Incomplete
                    } else {
                        FileErrorKind::Unreadable
                    },
                    ui_text::tr!(
                        "post_processing.foam_files.the_list_declares_entries_but_the",
                        count = count
                    ),
                )
            })?;
            self.pos += piece.len() as u64;
            for entry in piece.chunks_exact(entry_bytes) {
                each(entry)?;
            }
            left -= take;
        }
        self.expect(b')', "after its entries")
    }
}

/// How a mesh file is opened: a binary file is streamed (`ListStream`), an ascii one read whole.
enum Opened {
    Stream(Header),
    Whole(Vec<u8>, Header),
}

/// PST-16: a binary file's header comes from its first `HEAD_BYTES`; anything else (ascii, or a
/// header that does not fit there) is read whole, as before.
fn open_for_lists(path: &Path) -> Result<Opened, FileProblem> {
    if let Ok((head, len)) = read_head(path) {
        if len > head.len() as u64 {
            if let Ok(header) = parse_header(&head) {
                if matches!(header.format, Format::Binary { .. }) {
                    return Ok(Opened::Stream(header));
                }
            }
        }
    }
    open(path).map(|(bytes, header)| Opened::Whole(bytes, header))
}

fn decode_label(bytes: &[u8], big_endian: bool) -> Result<usize, FileProblem> {
    let value: i64 = match (bytes.len(), big_endian) {
        (4, false) => i64::from(i32::from_le_bytes(bytes.try_into().unwrap())),
        (4, true) => i64::from(i32::from_be_bytes(bytes.try_into().unwrap())),
        (8, false) => i64::from_le_bytes(bytes.try_into().unwrap()),
        (_, _) => i64::from_be_bytes(bytes.try_into().unwrap()),
    };
    usize::try_from(value).map_err(|_| {
        FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!(
                "post_processing.foam_files.the_list_holds_the_negative_index",
                value = value
            ),
        )
    })
}

pub(crate) fn decode_scalar(bytes: &[u8], big_endian: bool) -> f64 {
    match (bytes.len(), big_endian) {
        (4, false) => f64::from(f32::from_le_bytes(bytes.try_into().unwrap())),
        (4, true) => f64::from(f32::from_be_bytes(bytes.try_into().unwrap())),
        (8, false) => f64::from_le_bytes(bytes.try_into().unwrap()),
        (_, _) => f64::from_be_bytes(bytes.try_into().unwrap()),
    }
}

pub(crate) fn text_of(bytes: &[u8]) -> Result<&str, FileProblem> {
    std::str::from_utf8(bytes).map_err(|_| {
        FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!("post_processing.foam_files.it_is_not_readable_text_though"),
        )
    })
}

/// Reads an OpenFOAM ascii label list (a `cellSet`/`faceSet`, `owner`, or `neighbour` file):
/// the FoamFile header and `//`/`/* */` comments are skipped, then either the multi-line
/// `N\n(\n a\n b\n)` layout or the one-line `N(a b)` layout OpenFOAM uses for short lists is
/// read. Errors (rather than guessing) when the count does not match the entries; a list cut off
/// before its `)` is `Incomplete` (still being written), anything else `Damaged`.
pub fn parse_label_list(text: &str) -> Result<Vec<usize>, FileProblem> {
    let damaged = |detail: String| FileProblem::new(FileErrorKind::Damaged, detail);
    let without_block_comments = {
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find("/*") {
            out.push_str(&rest[..i]);
            match rest[i..].find("*/") {
                Some(j) => rest = &rest[i + j + 2..],
                None => {
                    rest = "";
                    break;
                }
            }
        }
        out.push_str(rest);
        out
    };
    let cleaned: String = without_block_comments
        .lines()
        .map(|l| l.find("//").map(|i| &l[..i]).unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n");
    // Skip the FoamFile { ... } header dictionary.
    let body = match cleaned.find("FoamFile") {
        Some(i) => {
            let after = &cleaned[i..];
            let close = after
                .find('}')
                .ok_or_else(|| damaged("the FoamFile header is not closed".to_string()))?;
            &after[close + 1..]
        }
        None => cleaned.as_str(),
    };
    let body = body.trim_start();
    let count_end = body.find(|c: char| !c.is_ascii_digit()).ok_or_else(|| {
        damaged(ui_text::tr!("post_processing.foam_files.the_list_has_no_after_its").to_string())
    })?;
    let count: usize = body[..count_end].parse().map_err(|_| {
        damaged(ui_text::tr!("post_processing.foam_files.the_list_does_not_start_with").to_string())
    })?;
    let after_count = body[count_end..].trim_start();
    let inner = after_count.strip_prefix('(').ok_or_else(|| {
        damaged(ui_text::tr!("post_processing.foam_files.the_list_has_no_after_its").to_string())
    })?;
    let close = inner.find(')').ok_or_else(|| {
        FileProblem::new(
            FileErrorKind::Incomplete,
            ui_text::tr!("post_processing.foam_files.the_list_is_not_closed_with"),
        )
    })?;
    let values: Vec<usize> = inner[..close]
        .split_whitespace()
        .map(|t| {
            t.parse::<usize>().map_err(|_| {
                damaged(ui_text::tr!(
                    "post_processing.foam_files.is_not_a_cell_face_index",
                    t = t
                ))
            })
        })
        .collect::<Result<_, _>>()?;
    if values.len() != count {
        return Err(damaged(ui_text::tr!(
            "post_processing.foam_files.the_list_declares_entries_but_holds",
            count = count,
            values = values.len()
        )));
    }
    Ok(values)
}

/// An integer list (`owner`, `neighbour`) in either format.
pub fn read_labels(path: &Path) -> Result<Vec<usize>, FileError> {
    read_labels_inner(path).map_err(|p| p.for_file(path))
}

/// A text file whose `FoamFile` header is present, as text, whatever format the header names. The
/// meshing crate reads the `sets/*` files this way: real OpenFOAM v2406 and OpenFOAM 11 write them
/// as ascii lists even under `writeFormat binary`. A file with no header, or that is not text, is
/// named, never guessed at.
pub fn read_checked_text(path: &Path) -> Result<String, FileError> {
    let bytes = read_bytes(path)?;
    let text = parse_header(&bytes)
        .and_then(|_| text_of(&bytes).map(str::to_string))
        .map_err(|p| p.for_file(path))?;
    Ok(text)
}

/// A field file as ASCII text: an ASCII file as it is, a binary one with each binary
/// `List<scalar|vector|symmTensor|tensor|sphericalTensor>` written out as ASCII numbers, so the
/// text parsers (boundary conditions, patch values) read either format. Labels in binary
/// `List<label>` are not expected in field files and are left as they are.
pub fn read_field_text(path: &Path) -> Result<String, FileError> {
    let bytes = read_bytes(path)?;
    field_text(&bytes).map_err(|p| p.for_file(path))
}

/// PST-16: a field file as ASCII text, without the cells' values: for a file too big to hold as
/// text comfortably, the header and the `boundaryField` block (what the boundary-condition and
/// patch-value readers want); a smaller file whole, as `read_field_text`. A multi-million-cell
/// binary `U` written out as text is several times the file's size, and only its patches were
/// ever read from it.
pub fn read_boundary_field_text(path: &Path) -> Result<String, FileError> {
    /// A file up to this size is read whole.
    const WHOLE_BYTES: u64 = if cfg!(test) { 8192 } else { 8 << 20 };
    let whole = || read_field_text(path);
    let Ok((head, len)) = read_head(path) else {
        return whole();
    };
    if len <= WHOLE_BYTES {
        return whole();
    }
    let Ok(header) = parse_header(&head) else {
        return whole();
    };
    let Some(at) = last_position_of(path, len, b"boundaryField") else {
        return whole();
    };
    let tail = read_from(path, at).map_err(|e| {
        FileProblem::new(
            FileErrorKind::Unreadable,
            ui_text::tr!("post_processing.foam_files.it_could_not_be_read", e = e),
        )
        .for_file(path)
    })?;
    let mut bytes = head[..header.end.min(head.len())].to_vec();
    bytes.push(b'\n');
    bytes.extend_from_slice(&tail);
    field_text(&bytes).map_err(|p| p.for_file(path))
}

/// Where `needle` last starts in the file at `path` (of `len` bytes), searched from the end in
/// windows, so only the file's tail is read when the needle is near it.
fn last_position_of(path: &Path, len: u64, needle: &[u8]) -> Option<u64> {
    use std::io::{Read, Seek};
    const WINDOW: u64 = 1 << 20;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buffer = Vec::new();
    let mut end = len;
    loop {
        let start = end.saturating_sub(WINDOW);
        file.seek(std::io::SeekFrom::Start(start)).ok()?;
        buffer.clear();
        std::io::Read::by_ref(&mut file)
            .take(end - start)
            .read_to_end(&mut buffer)
            .ok()?;
        if let Some(i) = buffer.windows(needle.len()).rposition(|w| w == needle) {
            return Some(start + i as u64);
        }
        if start == 0 {
            return None;
        }
        // The next window ends where this one's first needle-length-minus-one bytes begin.
        end = start + needle.len() as u64 - 1;
    }
}

/// The bytes of `path` from `at` to its end.
fn read_from(path: &Path, at: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek};
    let mut file = std::fs::File::open(path)?;
    file.seek(std::io::SeekFrom::Start(at))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn field_text(bytes: &[u8]) -> Result<String, FileProblem> {
    let header = parse_header(bytes)?;
    let (scalar_bytes, big_endian) = match header.format {
        Format::Ascii => return text_of(bytes).map(str::to_string),
        Format::Binary {
            scalar_bytes,
            big_endian,
            ..
        } => (scalar_bytes, big_endian),
    };
    const KINDS: [(&[u8], usize); 5] = [
        (b"List<scalar>", 1),
        (b"List<vector>", 3),
        (b"List<symmTensor>", 6),
        (b"List<tensor>", 9),
        (b"List<sphericalTensor>", 1),
    ];
    let mut out = Vec::with_capacity(bytes.len() * 2);
    let mut pos = 0;
    while pos < bytes.len() {
        let next = KINDS
            .iter()
            .filter_map(|(tag, n)| find(&bytes[pos..], tag).map(|i| (pos + i, tag.len(), *n)))
            .min_by_key(|(at, _, _)| *at);
        let Some((at, tag_len, components)) = next else {
            out.extend_from_slice(&bytes[pos..]);
            break;
        };
        out.extend_from_slice(&bytes[pos..at + tag_len]);
        let mut cursor = Cursor {
            bytes,
            pos: at + tag_len,
        };
        cursor.skip_blank();
        // `N{value}` (a uniform list) is ASCII even in a binary file: copy it as it is.
        let mut probe = Cursor {
            bytes,
            pos: cursor.pos
                + bytes[cursor.pos..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count(),
        };
        probe.skip_blank();
        if bytes.get(probe.pos) != Some(&b'(') {
            pos = at + tag_len;
            continue;
        }
        let data = cursor.list(components * scalar_bytes)?;
        let count = data.len() / (components * scalar_bytes);
        out.extend_from_slice(format!("\n{count}\n(\n").as_bytes());
        for item in data.chunks(components * scalar_bytes) {
            let values: Vec<String> = item
                .chunks(scalar_bytes)
                .map(|b| format!("{:?}", decode_scalar(b, big_endian)))
                .collect();
            if components == 1 {
                out.extend_from_slice(values[0].as_bytes());
            } else {
                out.extend_from_slice(format!("({})", values.join(" ")).as_bytes());
            }
            out.push(b'\n');
        }
        out.push(b')');
        pos = cursor.pos;
    }
    String::from_utf8(out).map_err(|_| {
        FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!("post_processing.foam_files.its_text_between_the_binary_lists"),
        )
    })
}

/// `points`: one `[x, y, z]` per point, in metres.
pub fn read_points(path: &Path) -> Result<Vec<[f64; 3]>, FileError> {
    read_points_inner(path).map_err(|p| p.for_file(path))
}

/// `faces`: each face's point indices. Binary files hold a `faceCompactList`.
pub fn read_faces(path: &Path) -> Result<Vec<Vec<usize>>, FileError> {
    read_faces_inner(path).map_err(|p| p.for_file(path))
}

/// A mesh file's bytes and header, with the file named in any error.
fn open(path: &Path) -> Result<(Vec<u8>, Header), FileProblem> {
    let bytes = read_bytes(path).map_err(|e| FileProblem::new(e.kind, e.detail))?;
    let header = parse_header(&bytes)?;
    Ok((bytes, header))
}

/// PST-16: one binary label list read from `start` in pieces; `convert` makes each entry.
fn stream_labels<T>(
    path: &Path,
    start: usize,
    label_bytes: usize,
    big_endian: bool,
    mut convert: impl FnMut(usize) -> Result<T, FileProblem>,
) -> Result<Vec<T>, FileProblem> {
    let mut stream = ListStream::open(path, start)?;
    stream_label_list(&mut stream, label_bytes, big_endian, &mut convert)
}

fn stream_label_list<T>(
    stream: &mut ListStream,
    label_bytes: usize,
    big_endian: bool,
    convert: &mut impl FnMut(usize) -> Result<T, FileProblem>,
) -> Result<Vec<T>, FileProblem> {
    let count = stream.list_start(label_bytes)?;
    let mut out = Vec::with_capacity(count);
    stream.entries(count, label_bytes, |c| {
        out.push(convert(decode_label(c, big_endian)?)?);
        Ok(())
    })?;
    Ok(out)
}

fn read_labels_inner(path: &Path) -> Result<Vec<usize>, FileProblem> {
    let (bytes, header) = match open_for_lists(path)? {
        Opened::Stream(header) => {
            let Format::Binary {
                label_bytes,
                big_endian,
                ..
            } = header.format
            else {
                unreachable!("only binary files are streamed")
            };
            return stream_labels(path, header.end, label_bytes, big_endian, Ok);
        }
        Opened::Whole(bytes, header) => (bytes, header),
    };
    match header.format {
        Format::Ascii => match crate::compact_mesh::fast_labels(&bytes, header.end) {
            Some(labels) => Ok(labels.into_iter().map(|l| l as usize).collect()),
            None => parse_label_list(text_of(&bytes)?),
        },
        Format::Binary {
            label_bytes,
            big_endian,
            ..
        } => {
            let mut cursor = Cursor {
                bytes: &bytes,
                pos: header.end,
            };
            cursor
                .list(label_bytes)?
                .chunks_exact(label_bytes)
                .map(|c| decode_label(c, big_endian))
                .collect()
        }
    }
}

/// `owner` / `neighbour` held as 32-bit labels (4 bytes a face instead of 8). A label past
/// 4,294,967,295 is named, never wrapped.
pub fn read_labels_u32(path: &Path) -> Result<Vec<u32>, FileError> {
    read_labels_u32_inner(path).map_err(|p| p.for_file(path))
}

fn too_big() -> FileProblem {
    FileProblem::new(
        FileErrorKind::Unsupported,
        ui_text::tr!("post_processing.foam_files.it_holds_an_index_past_4"),
    )
}

fn read_labels_u32_inner(path: &Path) -> Result<Vec<u32>, FileProblem> {
    let (bytes, header) = match open_for_lists(path)? {
        Opened::Stream(header) => {
            let Format::Binary {
                label_bytes,
                big_endian,
                ..
            } = header.format
            else {
                unreachable!("only binary files are streamed")
            };
            return stream_labels(path, header.end, label_bytes, big_endian, |l| {
                u32::try_from(l).map_err(|_| too_big())
            });
        }
        Opened::Whole(bytes, header) => (bytes, header),
    };
    match header.format {
        Format::Ascii => match crate::compact_mesh::fast_labels(&bytes, header.end) {
            Some(labels) => Ok(labels),
            None => parse_label_list(text_of(&bytes)?)?
                .into_iter()
                .map(|l| u32::try_from(l).map_err(|_| too_big()))
                .collect(),
        },
        Format::Binary {
            label_bytes,
            big_endian,
            ..
        } => {
            let mut cursor = Cursor {
                bytes: &bytes,
                pos: header.end,
            };
            cursor
                .list(label_bytes)?
                .chunks_exact(label_bytes)
                .map(|c| {
                    decode_label(c, big_endian)
                        .and_then(|l| u32::try_from(l).map_err(|_| too_big()))
                })
                .collect()
        }
    }
}

fn read_points_inner(path: &Path) -> Result<Vec<[f64; 3]>, FileProblem> {
    let (bytes, header) = match open_for_lists(path)? {
        Opened::Stream(header) => {
            let Format::Binary {
                scalar_bytes,
                big_endian,
                ..
            } = header.format
            else {
                unreachable!("only binary files are streamed")
            };
            let mut stream = ListStream::open(path, header.end)?;
            let entry = 3 * scalar_bytes;
            let count = stream.list_start(entry)?;
            let mut points = Vec::with_capacity(count);
            stream.entries(count, entry, |p| {
                let c = |i: usize| {
                    decode_scalar(&p[i * scalar_bytes..(i + 1) * scalar_bytes], big_endian)
                };
                points.push([c(0), c(1), c(2)]);
                Ok(())
            })?;
            return Ok(points);
        }
        Opened::Whole(bytes, header) => (bytes, header),
    };
    match header.format {
        Format::Ascii => match crate::compact_mesh::fast_points(&bytes, header.end) {
            Some(points) => Ok(points),
            None => crate::poly_mesh::parse_points(text_of(&bytes)?).map_err(|_| {
                FileProblem::new(
                    FileErrorKind::Incomplete,
                    ui_text::tr!("post_processing.foam_files.its_points_list_is_incomplete_or"),
                )
            }),
        },
        Format::Binary {
            scalar_bytes,
            big_endian,
            ..
        } => {
            let mut cursor = Cursor {
                bytes: &bytes,
                pos: header.end,
            };
            let data = cursor.list(3 * scalar_bytes)?;
            Ok(data
                .chunks_exact(3 * scalar_bytes)
                .map(|p| {
                    let c = |i: usize| {
                        decode_scalar(&p[i * scalar_bytes..(i + 1) * scalar_bytes], big_endian)
                    };
                    [c(0), c(1), c(2)]
                })
                .collect())
        }
    }
}

fn read_faces_inner(path: &Path) -> Result<Vec<Vec<usize>>, FileProblem> {
    read_faces_compact_inner(path).map(|faces| faces.to_vecs())
}

/// `faces` held as one offsets array and one 32-bit label array (`CompactFaces`), about a
/// third of the memory of a `Vec` per face.
pub fn read_faces_compact(path: &Path) -> Result<crate::compact_mesh::CompactFaces, FileError> {
    read_faces_compact_inner(path).map_err(|p| p.for_file(path))
}

fn read_faces_compact_inner(path: &Path) -> Result<crate::compact_mesh::CompactFaces, FileProblem> {
    use crate::compact_mesh::CompactFaces;
    let (bytes, header) = match open_for_lists(path)? {
        Opened::Stream(header) => {
            let Format::Binary {
                label_bytes,
                big_endian,
                ..
            } = header.format
            else {
                unreachable!("only binary files are streamed")
            };
            if header.class != "faceCompactList" {
                return Err(not_compact_list(&header.class));
            }
            let mut stream = ListStream::open(path, header.end)?;
            let offsets = stream_label_list(&mut stream, label_bytes, big_endian, &mut |l| {
                u32::try_from(l).map_err(|_| too_big())
            })?;
            let labels = stream_label_list(&mut stream, label_bytes, big_endian, &mut |l| {
                u32::try_from(l).map_err(|_| too_big())
            })?;
            return compact_faces_from_parts(offsets, labels);
        }
        Opened::Whole(bytes, header) => (bytes, header),
    };
    match header.format {
        Format::Ascii => match crate::compact_mesh::fast_faces(&bytes, header.end) {
            Some(faces) => Ok(faces),
            None => {
                let faces = crate::poly_mesh::parse_faces(text_of(&bytes)?).map_err(|_| {
                    FileProblem::new(
                        FileErrorKind::Incomplete,
                        ui_text::tr!("post_processing.foam_files.its_faces_list_is_incomplete_or"),
                    )
                })?;
                CompactFaces::from_vecs(&faces).ok_or_else(too_big)
            }
        },
        Format::Binary {
            label_bytes,
            big_endian,
            ..
        } => {
            if header.class != "faceCompactList" {
                return Err(not_compact_list(&header.class));
            }
            let mut cursor = Cursor {
                bytes: &bytes,
                pos: header.end,
            };
            let offsets: Vec<u32> = cursor
                .list(label_bytes)?
                .chunks_exact(label_bytes)
                .map(|c| {
                    decode_label(c, big_endian)
                        .and_then(|l| u32::try_from(l).map_err(|_| too_big()))
                })
                .collect::<Result<_, _>>()?;
            let labels: Vec<u32> = cursor
                .list(label_bytes)?
                .chunks_exact(label_bytes)
                .map(|c| {
                    decode_label(c, big_endian)
                        .and_then(|l| u32::try_from(l).map_err(|_| too_big()))
                })
                .collect::<Result<_, _>>()?;
            compact_faces_from_parts(offsets, labels)
        }
    }
}

/// PST-16: the labels of a streamed `faces` file handed out about this many at a time.
const FACE_CHUNK_LABELS: usize = if cfg!(test) { 16 } else { 1 << 20 };

/// PST-16: `faces` read as runs of whole faces, each handed to `each` in face order, so a mesh
/// of many millions of faces never has all its point labels in memory at once (only the
/// offsets, 4 bytes a face, and one run). A binary file is streamed from disk; an ascii or small
/// one is read whole and handed over as one run. The result is the face count.
///
/// An error from `each` stops the read and is returned.
pub fn stream_faces(
    path: &Path,
    mut each: impl FnMut(crate::compact_mesh::FaceChunk<'_>) -> Result<(), FileProblem>,
) -> Result<usize, FileError> {
    stream_faces_inner(path, &mut each).map_err(|p| p.for_file(path))
}

fn stream_faces_inner(
    path: &Path,
    each: &mut dyn FnMut(crate::compact_mesh::FaceChunk<'_>) -> Result<(), FileProblem>,
) -> Result<usize, FileProblem> {
    use crate::compact_mesh::FaceChunk;
    let header = match open_for_lists(path)? {
        Opened::Stream(header) => header,
        Opened::Whole(..) => {
            let faces = read_faces_compact_inner(path)?;
            each(faces.as_chunk())?;
            return Ok(faces.len());
        }
    };
    let Format::Binary {
        label_bytes,
        big_endian,
        ..
    } = header.format
    else {
        unreachable!("only binary files are streamed")
    };
    if header.class != "faceCompactList" {
        return Err(not_compact_list(&header.class));
    }
    let mut stream = ListStream::open(path, header.end)?;
    let offsets = stream_label_list(&mut stream, label_bytes, big_endian, &mut |l| {
        u32::try_from(l).map_err(|_| too_big())
    })?;
    let label_count = stream.list_start(label_bytes)?;
    if offsets.first() != Some(&0)
        || offsets.last().map(|o| *o as usize) != Some(label_count)
        || offsets.windows(2).any(|w| w[0] > w[1])
    {
        return Err(FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!("post_processing.foam_files.its_face_offsets_do_not_match"),
        ));
    }
    let faces = offsets.len() - 1;
    // The labels read so far and not yet handed out: `buffer[0]` is label `base`; the next face
    // to hand out is `next`.
    let mut buffer: Vec<u32> = Vec::with_capacity(FACE_CHUNK_LABELS + 64);
    let mut base = 0u32;
    let mut next = 0usize;
    let mut hand_out = |buffer: &mut Vec<u32>,
                        base: &mut u32,
                        next: &mut usize,
                        all: bool|
     -> Result<(), FileProblem> {
        let have_to = *base as usize + buffer.len();
        // Faces from `next` whose last label is already in the buffer.
        let ready = if all {
            faces - *next
        } else {
            offsets[*next + 1..].partition_point(|&o| (o as usize) <= have_to)
        };
        if ready == 0 {
            return Ok(());
        }
        let end = *next + ready;
        each(FaceChunk {
            first: *next,
            offsets: &offsets[*next..=end],
            labels: buffer,
            label_base: *base,
        })?;
        let used = (offsets[end] - *base) as usize;
        buffer.drain(..used);
        *base = offsets[end];
        *next = end;
        Ok(())
    };
    stream.entries(label_count, label_bytes, |c| {
        buffer.push(u32::try_from(decode_label(c, big_endian)?).map_err(|_| too_big())?);
        if buffer.len() >= FACE_CHUNK_LABELS {
            hand_out(&mut buffer, &mut base, &mut next, false)?;
        }
        Ok(())
    })?;
    hand_out(&mut buffer, &mut base, &mut next, true)?;
    Ok(faces)
}

fn not_compact_list(class: &str) -> FileProblem {
    FileProblem::new(
        FileErrorKind::Unsupported,
        ui_text::tr!(
            "post_processing.foam_files.it_is_a_binary_file_orion",
            class = class
        ),
    )
}

/// A `faceCompactList`'s two lists as faces, the offsets checked against the labels.
fn compact_faces_from_parts(
    offsets: Vec<u32>,
    labels: Vec<u32>,
) -> Result<crate::compact_mesh::CompactFaces, FileProblem> {
    if offsets.first() != Some(&0) || offsets.last().map(|o| *o as usize) != Some(labels.len()) {
        return Err(FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!("post_processing.foam_files.its_face_offsets_do_not_match_2"),
        ));
    }
    crate::compact_mesh::CompactFaces::from_offsets_and_labels(offsets, labels).ok_or_else(|| {
        FileProblem::new(
            FileErrorKind::Damaged,
            ui_text::tr!("post_processing.foam_files.its_face_offsets_are_out_of"),
        )
    })
}

/// MON-21: `text` up to and including its last newline. A solver appends to a log-like file
/// (probes, surface values) a row at a time, and a read can catch the last row cut off inside
/// a number (`0.12` of `0.1234`), which would plot as a wrong value. OpenFOAM ends every row
/// with a newline, so the text after the last one is a row still being written.
pub fn complete_lines(text: &str) -> &str {
    match text.rfind('\n') {
        Some(end) => &text[..=end],
        None => "",
    }
}

#[cfg(test)]
mod field_text_tests {
    use super::*;

    /// PST-01: a binary field file reads as the ASCII file OpenFOAM would write.
    #[test]
    fn test_pst_01_binary_field_reads_as_ascii_text() {
        let mut bytes = b"FoamFile\n{\n    format binary;\n    arch \"LSB;label=32;scalar=64\";\n    class volVectorField;\n}\ndimensions [0 1 -1 0 0 0 0];\ninternalField nonuniform List<vector> 2(".to_vec();
        for v in [1.0_f64, 2.0, 3.0, -4.5, 0.25, 6e-7] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        bytes.extend_from_slice(b");\nboundaryField\n{\n    wall\n    {\n        type fixedValue;\n        value nonuniform List<scalar> 1(");
        bytes.extend_from_slice(&7.5_f64.to_le_bytes());
        bytes.extend_from_slice(b");\n    }\n    other\n    {\n        type calculated;\n        value nonuniform List<scalar> 3{2};\n    }\n}\n");
        let text = field_text(&bytes).unwrap();
        assert!(
            text.contains("List<vector>\n2\n(\n(1.0 2.0 3.0)\n(-4.5 0.25 6e-7)\n);"),
            "{text}"
        );
        assert!(text.contains("List<scalar>\n1\n(\n7.5\n);"), "{text}");
        assert!(text.contains("List<scalar> 3{2};"), "{text}");
        // ASCII files come back as they are.
        let ascii = b"FoamFile\n{\n    format ascii;\n}\ninternalField uniform 0;\n";
        assert_eq!(field_text(ascii).unwrap().as_bytes(), ascii);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(class: &str, arch: Option<&str>) -> Vec<u8> {
        let arch = arch.map_or(String::new(), |a| format!("    arch        \"{a}\";\n"));
        format!(
            "/*---*\\\n| banner |\n\\*---*/\nFoamFile\n{{\n    version     2.0;\n    format      \
             binary;\n{arch}    class       {class};\n    note        \"nPoints:2 }} odd\";\n    \
             object      x;\n}}\n// * * * * * //\n\n"
        )
        .into_bytes()
    }

    fn labels32(values: &[i32]) -> Vec<u8> {
        let mut out = format!("{}\n(", values.len()).into_bytes();
        for v in values {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(b")\n");
        out
    }

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-foam-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Issue #112: a binary label list reads as OpenFOAM writes it, with and without an `arch`
    /// entry (OpenFOAM 11 omits it), and in 64-bit and big-endian layouts; the comment lines
    /// between the header and the data are skipped, and a `}` inside a quoted header note does
    /// not end the header.
    #[test]
    fn test_issue_112_binary_label_lists_in_every_layout() {
        let mut bytes = header("labelList", Some("LSB;label=32;scalar=64"));
        bytes.extend(labels32(&[0, 7, 300_000]));
        assert_eq!(
            read_labels(&file("labels-v2406", &bytes)).unwrap(),
            vec![0, 7, 300_000]
        );
        let mut bytes = header("labelList", None);
        bytes.extend(labels32(&[4, 5]));
        assert_eq!(
            read_labels(&file("labels-of11", &bytes)).unwrap(),
            vec![4, 5]
        );

        let mut bytes = header("labelList", Some("LSB;label=64;scalar=64"));
        bytes.extend(b"2\n(");
        for v in [3i64, 1 << 40] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(b")\n");
        assert_eq!(
            read_labels(&file("labels-64", &bytes)).unwrap(),
            vec![3, 1 << 40]
        );

        let mut bytes = header("labelList", Some("MSB;label=32;scalar=64"));
        bytes.extend(b"2\n(");
        for v in [9i32, 258] {
            bytes.extend(v.to_be_bytes());
        }
        bytes.extend(b")\n");
        assert_eq!(
            read_labels(&file("labels-be", &bytes)).unwrap(),
            vec![9, 258]
        );

        let mut bytes = header("labelList", None);
        bytes.extend(b"0()\n");
        assert_eq!(
            read_labels(&file("labels-empty", &bytes)).unwrap(),
            Vec::<usize>::new()
        );
    }

    /// Issue #112: binary points (64- and 32-bit scalars) and a faceCompactList read back.
    #[test]
    fn test_issue_112_binary_points_and_compact_faces() {
        let mut bytes = header("vectorField", Some("LSB;label=32;scalar=64"));
        bytes.extend(b"2\n(");
        for v in [0.5f64, -1.0, 2.0, 1e-3, 0.0, 7.25] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(b")\n");
        assert_eq!(
            read_points(&file("points-64", &bytes)).unwrap(),
            vec![[0.5, -1.0, 2.0], [1e-3, 0.0, 7.25]]
        );
        let mut bytes = header("vectorField", Some("LSB;label=32;scalar=32"));
        bytes.extend(b"1\n(");
        for v in [0.5f32, 1.5, -2.0] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(b")\n");
        assert_eq!(
            read_points(&file("points-32", &bytes)).unwrap(),
            vec![[0.5, 1.5, -2.0]]
        );

        // A triangle and a quad: offsets 0, 3, 7, then the 7 point labels.
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&[0, 3, 7]));
        bytes.extend(labels32(&[0, 1, 2, 3, 4, 5, 6]));
        assert_eq!(
            read_faces(&file("faces", &bytes)).unwrap(),
            vec![vec![0, 1, 2], vec![3, 4, 5, 6]]
        );
    }

    /// Issue #112: a text file under a binary case (a set, as real v2406 and OpenFOAM 11 write it)
    /// reads as text whatever its header says; one with no header, or that is not text, is named.
    #[test]
    fn test_issue_112_checked_text_reads_a_set_under_a_binary_header() {
        let mut bytes = header("faceSet", Some("LSB;label=32;scalar=64"));
        bytes.extend(
            b"3
(
4
5
6
)
",
        );
        let text = read_checked_text(&file("set", &bytes)).unwrap();
        assert!(text.ends_with(
            "3
(
4
5
6
)
"
        ));

        let mut bytes = header("faceSet", None);
        bytes.extend([0xff, 0xfe, 0x00]);
        let err = read_checked_text(&file("set-garbled", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged);
        assert!(err.detail.contains("not readable text"), "{err}");
        assert_eq!(err.file, "set-garbled");
    }

    /// Issue #112 review (no silent fallback) and issue #151: a file with no FoamFile header is a
    /// named `Damaged` problem for every reader (never `Incomplete`, "still being written"),
    /// naming the file relative to the case and giving the next action.
    #[test]
    fn test_issue_112_a_file_with_no_header_is_a_named_error() {
        let dir = std::env::temp_dir()
            .join(format!("orion-headerless-{}", std::process::id()))
            .join("constant")
            .join("polyMesh");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("owner");
        std::fs::write(&path, b"3\n(\n4\n5\n6\n)\n").unwrap();
        for result in [
            read_labels(&path).map(drop),
            read_checked_text(&path).map(drop),
            read_points(&path).map(drop),
            read_faces(&path).map(drop),
        ] {
            let err = result.unwrap_err();
            assert_eq!(err.kind, FileErrorKind::Damaged);
            assert_eq!(err.file, "constant/polyMesh/owner");
            let shown = err.to_string();
            assert!(shown.contains("no FoamFile header"), "{shown}");
            assert!(shown.contains("Run the case again"), "{shown}");
            assert!(!shown.contains(dir.to_str().unwrap()), "{shown}");
        }
    }

    /// Issue #151: case-relative names never carry an absolute path.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_issue_151_case_relative_names() {
        let p = Path::new(r"C:\Users\someone\proj\case\constant\polyMesh\sets\skewFaces");
        assert_eq!(case_relative(p), "constant/polyMesh/sets/skewFaces");
        let p = Path::new(r"C:\Users\someone\proj\case\1000\p");
        assert_eq!(case_relative(p), "1000/p");
        let p = Path::new(r"C:\Users\someone\proj\case\system\controlDict");
        assert_eq!(case_relative(p), "system/controlDict");
        assert_eq!(case_relative(Path::new(r"C:\x\y\points")), "points");
        // A case under a folder called `system` or `constant` never shows that parent folder.
        assert_eq!(
            case_relative(Path::new(r"C:\system\wing\mesh.log")),
            "mesh.log"
        );
        assert_eq!(
            case_relative(Path::new(r"C:\constant\wing\log.txt")),
            "log.txt"
        );
        assert_eq!(
            case_relative(Path::new(r"C:\system\wing\constant\polyMesh\points")),
            "constant/polyMesh/points"
        );
        assert_eq!(case_relative(Path::new(r"C:\system\wing\0.5\p")), "0.5/p");
    }

    /// Issue #151 review: every path inside the case keeps its case-relative path — multi-region
    /// meshes, processor folders and `0.orig` — and only a path outside any case is the bare
    /// file name.
    #[test]
    #[cfg_attr(not(windows), ignore = "uses Windows paths")]
    fn test_issue_151_case_relative_keeps_regions_processors_and_orig() {
        for (case, expected) in [
            (
                r"C:\x\case\constant\fluid\polyMesh\points",
                "constant/fluid/polyMesh/points",
            ),
            (
                r"C:\x\case\processor0\constant\polyMesh\points",
                "processor0/constant/polyMesh/points",
            ),
            (r"C:\x\case\processor3\1000\p", "processor3/1000/p"),
            (r"C:\x\case\0.orig\p", "0.orig/p"),
        ] {
            assert_eq!(case_relative(Path::new(case)), expected, "{case}");
        }
        // On disk: the case is the nearest folder holding system/controlDict, whatever the
        // folders above or inside it are called.
        let case = std::env::temp_dir()
            .join(format!("orion-casebase-{}", std::process::id()))
            .join("system")
            .join("wing");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(case.join("system").join("controlDict"), "x").unwrap();
        for relative in [
            "constant/fluid/polyMesh/points",
            "processor0/constant/polyMesh/points",
            "0.orig/p",
            "postProcessing/forces/0/force.dat",
        ] {
            assert_eq!(case_relative(&case.join(relative)), relative);
        }
        assert_eq!(case_relative(&case.join("mesh-run.log")), "mesh-run.log");
        // Outside the case: the bare file name.
        assert_eq!(
            case_relative(Path::new(r"C:\elsewhere\notes.txt")),
            "notes.txt"
        );
        std::fs::remove_dir_all(case.parent().unwrap().parent().unwrap()).ok();
    }

    /// Issue #112 review: a truncated binary file, and a count larger than the file, each give
    /// the same `Incomplete` error in every reader (the count is checked before anything is sized
    /// from it), and a list cut just before its closing `)` is `Incomplete` too.
    #[test]
    fn test_issue_112_truncated_and_oversized_binary_lists_are_named_errors() {
        let incomplete = |err: FileError, count: &str| {
            assert_eq!(err.kind, FileErrorKind::Incomplete, "{err}");
            assert!(
                err.detail.contains(&format!(
                    "declares {count} entries but the file ends sooner"
                )),
                "{err}"
            );
        };
        // Truncated: 3 labels declared, only 1 label's bytes present.
        let mut bytes = header("labelList", None);
        bytes.extend(b"3\n(");
        bytes.extend(1i32.to_le_bytes());
        incomplete(read_labels(&file("trunc-labels", &bytes)).unwrap_err(), "3");
        // Truncated points: 2 declared, 1 point (3 doubles) present.
        let mut bytes = header("vectorField", Some("LSB;label=32;scalar=64"));
        bytes.extend(b"2\n(");
        for v in [1.0f64, 2.0, 3.0] {
            bytes.extend(v.to_le_bytes());
        }
        incomplete(read_points(&file("trunc-points", &bytes)).unwrap_err(), "2");
        // Truncated faces: the offsets list is whole, the labels list is cut.
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&[0, 3]));
        bytes.extend(b"3\n(");
        bytes.extend(0i32.to_le_bytes());
        incomplete(read_faces(&file("trunc-faces", &bytes)).unwrap_err(), "3");
        // A count far larger than the file (and than memory) is refused, not allocated.
        for (name, class) in [
            ("big-labels", "labelList"),
            ("big-points", "vectorField"),
            ("big-faces", "faceCompactList"),
        ] {
            let mut bytes = header(class, None);
            bytes.extend(b"4000000000\n(");
            let path = file(name, &bytes);
            let err = match class {
                "labelList" => read_labels(&path).unwrap_err(),
                "vectorField" => read_points(&path).unwrap_err(),
                _ => read_faces(&path).unwrap_err(),
            };
            incomplete(err, "4000000000");
        }
        // All entries present but the closing ')' missing: the file was cut at its end.
        let mut bytes = header("labelList", None);
        bytes.extend(b"1\n(");
        bytes.extend(5i32.to_le_bytes());
        let err = read_labels(&file("no-close", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Incomplete);
        assert!(err.detail.contains("has no ')'"), "{err}");
    }

    /// PST-16: a binary file larger than the header window is streamed in pieces; the answers
    /// are what reading it whole gives, across several pieces.
    #[test]
    fn test_pst_16_large_binary_lists_stream_to_the_same_values() {
        let n = 30_000;
        let values: Vec<i32> = (0..n).map(|i| (i * 7) % 1000).collect();
        let mut bytes = header("labelList", None);
        bytes.extend(labels32(&values));
        assert!(bytes.len() > HEAD_BYTES);
        let path = file("stream-labels", &bytes);
        assert!(matches!(open_for_lists(&path), Ok(Opened::Stream(_))));
        let expected: Vec<usize> = values.iter().map(|v| *v as usize).collect();
        assert_eq!(read_labels(&path).unwrap(), expected);
        let u32s: Vec<u32> = values.iter().map(|v| *v as u32).collect();
        assert_eq!(read_labels_u32(&path).unwrap(), u32s);

        // Points: 5,000 points of three doubles.
        let mut bytes = header("vectorField", Some("LSB;label=32;scalar=64"));
        bytes.extend(b"5000\n(");
        for i in 0..5000 {
            for c in 0..3 {
                bytes.extend(((i * 3 + c) as f64 * 0.5).to_le_bytes());
            }
        }
        bytes.extend(b")\n");
        let points = read_points(&file("stream-points", &bytes)).unwrap();
        assert_eq!(points.len(), 5000);
        assert_eq!(points[4999], [14997.0 * 0.5, 14998.0 * 0.5, 14999.0 * 0.5]);

        // Faces: 6,000 quads as a faceCompactList.
        let offsets: Vec<i32> = (0..=6000).map(|i| i * 4).collect();
        let labels: Vec<i32> = (0..24_000).map(|i| i % 9000).collect();
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&offsets));
        bytes.extend(labels32(&labels));
        let path = file("stream-faces", &bytes);
        let faces = read_faces_compact(&path).unwrap().to_vecs();
        assert_eq!(faces.len(), 6000);
        assert_eq!(
            faces[5999],
            vec![23_996 % 9000, 23_997 % 9000, 23_998 % 9000, 23_999 % 9000]
        );
        assert_eq!(read_faces(&path).unwrap()[1], vec![4, 5, 6, 7]);
    }

    /// PST-16: a big field file's boundary text is its header and `boundaryField` block with
    /// the binary patch lists written out, and does not carry the cells' values; a small file
    /// reads whole.
    #[test]
    fn test_pst_16_boundary_field_text_leaves_out_the_cell_values() {
        let build = |cells: usize| {
            let mut bytes = b"FoamFile\n{\n    version     2.0;\n    format      binary;\n    arch        \"LSB;label=32;scalar=64\";\n    class       volVectorField;\n    object      U;\n}\ndimensions [0 1 -1 0 0 0 0];\ninternalField nonuniform List<vector>\n".to_vec();
            bytes.extend(format!("{cells}\n(").into_bytes());
            for c in 0..cells {
                for k in 0..3 {
                    bytes.extend(((c * 3 + k) as f64).to_le_bytes());
                }
            }
            bytes.extend_from_slice(b")\n;\nboundaryField\n{\n    wall\n    {\n        type fixedValue;\n        value nonuniform List<vector> 2(");
            for v in [1.5f64, 2.5, 3.5, 4.5, 5.5, 6.5] {
                bytes.extend(v.to_le_bytes());
            }
            bytes.extend_from_slice(b");\n    }\n}\n");
            bytes
        };
        // 3,000 cells: 72 kB, well past the (test) whole-file size.
        let big = file("boundary-text-big", &build(3000));
        let text = read_boundary_field_text(&big).unwrap();
        assert!(text.contains("class       volVectorField"), "{text}");
        assert!(text.contains("boundaryField"), "{text}");
        assert!(text.contains("(1.5 2.5 3.5)"), "{text}");
        assert!(text.contains("(4.5 5.5 6.5)"), "{text}");
        assert!(
            !text.contains("internalField"),
            "the cell values are left out"
        );
        assert!(text.len() < 1000, "{} bytes", text.len());
        // A small file is the whole text.
        let small = file("boundary-text-small", &build(2));
        let text = read_boundary_field_text(&small).unwrap();
        assert!(text.contains("internalField"), "{text}");
        assert!(text.contains("(4.5 5.5 6.5)"), "{text}");
        // The needle straddling a window edge is still found: the search reads in windows.
        let path = file("boundary-text-window", &build(3000));
        let len = std::fs::metadata(&path).unwrap().len();
        assert!(last_position_of(&path, len, b"boundaryField").is_some());
        assert_eq!(last_position_of(&path, len, b"no such words"), None);
    }

    /// PST-16: `stream_faces` hands out whole faces in runs (a run is cut where a face ends, so a
    /// face whose labels straddle the read buffer comes out whole), in order, and every face
    /// comes out as `read_faces_compact` gives it. Triangles, quads and a 5-gon are mixed.
    #[test]
    fn test_pst_16_stream_faces_hands_out_whole_faces_in_order() {
        let mut offsets = vec![0i32];
        let mut labels: Vec<i32> = Vec::new();
        for f in 0..4000 {
            let size = [3, 4, 5, 4][f % 4];
            for k in 0..size {
                labels.push(((f * 11 + k * 3) % 9000) as i32);
            }
            offsets.push(labels.len() as i32);
        }
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&offsets));
        bytes.extend(labels32(&labels));
        let path = file("stream-faces-runs", &bytes);
        assert!(matches!(open_for_lists(&path), Ok(Opened::Stream(_))));
        let whole = read_faces_compact(&path).unwrap();
        let mut seen = 0usize;
        let mut runs = 0usize;
        let count = stream_faces(&path, |chunk| {
            assert_eq!(chunk.first, seen, "runs come in face order");
            for (index, face) in chunk.iter() {
                assert_eq!(Some(face), whole.get(index), "face {index}");
                seen += 1;
            }
            runs += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!((count, seen), (4000, 4000));
        assert!(
            runs > 100,
            "{runs} runs: the labels were read in many pieces"
        );

        // An error from the receiver stops the read and comes back.
        let err = stream_faces(&path, |_| {
            Err(FileProblem::new(FileErrorKind::Damaged, "stop here"))
        })
        .unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged);

        // Offsets that run backwards, or do not end at the label count, are damaged.
        let mut bad = offsets.clone();
        bad.swap(10, 11);
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&bad));
        bytes.extend(labels32(&labels));
        let err = stream_faces(&file("stream-faces-bad", &bytes), |_| Ok(())).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged, "{err}");
        let mut short = offsets;
        *short.last_mut().unwrap() -= 1;
        let mut bytes = header("faceCompactList", None);
        bytes.extend(labels32(&short));
        bytes.extend(labels32(&labels));
        let err = stream_faces(&file("stream-faces-short", &bytes), |_| Ok(())).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged, "{err}");
    }

    /// PST-16: an ascii `faces` file comes out as one run holding every face.
    #[test]
    fn test_pst_16_stream_faces_reads_an_ascii_file_as_one_run() {
        let text = "FoamFile\n{\n    format ascii;\n    class faceList;\n}\n2\n(\n4(0 1 2 3)\n3(0 1 2)\n)\n";
        let path = file("stream-faces-ascii", text.as_bytes());
        let mut runs = Vec::new();
        let count = stream_faces(&path, |chunk| {
            runs.push(
                chunk
                    .iter()
                    .map(|(i, f)| (i, f.to_vec()))
                    .collect::<Vec<_>>(),
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(runs, vec![vec![(0, vec![0, 1, 2, 3]), (1, vec![0, 1, 2])]]);
    }

    /// PST-16: a streamed list that is cut off, or has no closing `)`, is named as such.
    #[test]
    fn test_pst_16_large_binary_lists_that_end_early_are_incomplete() {
        let values: Vec<i32> = (0..30_000).collect();
        let mut bytes = header("labelList", None);
        bytes.extend(labels32(&values));
        let mut cut = bytes.clone();
        cut.truncate(cut.len() - 1000);
        let err = read_labels(&file("stream-cut", &cut)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Incomplete, "{err}");
        assert!(err
            .detail
            .contains("declares 30000 entries but the file ends sooner"));
        let mut no_close = bytes.clone();
        no_close.truncate(no_close.len() - 2); // the ')' and the newline
        let err = read_labels(&file("stream-no-close", &no_close)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Incomplete, "{err}");
        assert!(err.detail.contains("has no ')'"), "{err}");
        let mut negative = header("labelList", None);
        let mut values = values;
        values[20_000] = -3;
        negative.extend(labels32(&values));
        let err = read_labels(&file("stream-negative", &negative)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged, "{err}");
    }

    /// Issue #112 review: header entries that share a line (`format binary; class labelList;`)
    /// are read, and a quoted value holding `;` (the `arch` string) stays whole.
    #[test]
    fn test_issue_112_header_entries_may_share_a_line() {
        let mut bytes =
            b"FoamFile\n{ version 2.0; format binary; arch \"MSB;label=32;scalar=64\"; \
                          class labelList; object owner; }\n// * * //\n"
                .to_vec();
        bytes.extend(b"2\n(");
        for v in [9i32, 258] {
            bytes.extend(v.to_be_bytes());
        }
        bytes.extend(b")\n");
        assert_eq!(
            read_labels(&file("one-line-header", &bytes)).unwrap(),
            vec![9, 258]
        );
        let h = parse_header(&bytes).unwrap();
        assert_eq!(h.class, "labelList");
        assert_eq!(
            h.format,
            Format::Binary {
                label_bytes: 4,
                scalar_bytes: 8,
                big_endian: true
            }
        );
    }

    /// Ascii files still read through the existing text parsers.
    #[test]
    fn test_issue_112_ascii_files_are_unchanged() {
        let text = "FoamFile\n{\n    format ascii;\n    class labelList;\n}\n3\n(\n4\n5\n6\n)\n";
        assert_eq!(
            read_labels(&file("ascii", text.as_bytes())).unwrap(),
            vec![4, 5, 6]
        );
    }

    /// Issue #112: what cannot be read is named, never guessed: a truncated list (a file
    /// still being written), a count larger than the file, a negative label, a compressed
    /// file, and binary faces that are not a faceCompactList.
    #[test]
    fn test_issue_112_unreadable_binary_files_are_named_problems() {
        let mut bytes = header("labelList", None);
        bytes.extend(labels32(&[1, 2, 3]));
        bytes.truncate(bytes.len() - 6);
        let err = read_labels(&file("truncated", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Incomplete, "{err}");

        let mut bytes = header("labelList", None);
        bytes.extend(b"999999999999\n(");
        let err = read_labels(&file("huge-count", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Incomplete, "{err}");

        let mut bytes = header("labelList", None);
        bytes.extend(labels32(&[-1]));
        let err = read_labels(&file("negative", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Damaged, "{err}");
        assert!(err.detail.contains("negative"), "{err}");

        let path = file("owner.gz", b"not read");
        let missing = path.with_file_name("owner");
        let err = read_labels(&missing).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Compressed, "{err}");
        assert!(
            err.to_string().contains("compressed .gz")
                && err.to_string().contains("writeCompression off"),
            "{err}"
        );

        let mut bytes = header("faceList", None);
        bytes.extend(labels32(&[0]));
        let err = read_faces(&file("faces-plain", &bytes)).unwrap_err();
        assert_eq!(err.kind, FileErrorKind::Unsupported, "{err}");
        assert!(
            err.detail.contains("faceCompactList") && err.to_string().contains("writeFormat ascii"),
            "{err}"
        );
    }
}
