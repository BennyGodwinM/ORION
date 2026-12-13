//! Tails the `forceCoeffs` function object's output file for live Cl/Cd/Cm plotting.
//! TOR-04-PAzJ5Rl.
//!
//! The two OpenFOAM distributions this project targets name and lay out this file differently:
//! OpenFOAM 11 writes `forceCoeffs.dat` (`Time Cm Cd Cl Cl(f) Cl(r)`); ESI OpenFOAM v2406 writes
//! `coefficient.dat` — on a real run (Epic KkBQccl, WSL2 backend)
//! `Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch CmRoll CmYaw …`, with the pitching moment in
//! `CmPitch`. The columns are therefore read by name from the file's own `# Time …` header line
//! (`CoeffColumns`); `ForceCoeffsFileFormat::detect` (from the file name) only picks the layout
//! assumed before a header has been read.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ForceCoeffSample {
    pub iteration: u32,
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
}

/// Which OpenFOAM distribution's forceCoeffs output layout a file uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceCoeffsFileFormat {
    /// OpenFOAM 11's `forceCoeffs.dat`: `Time Cm Cd Cl Cl(f) Cl(r)`.
    OpenFoam11,
    /// ESI OpenFOAM v2406's `coefficient.dat`: `Time Cd Cs Cl CmRoll CmPitch CmYaw ...` — read
    /// here as if `Cm` were `CmPitch`, the aerodynamic pitching moment OpenFOAM 11's plain `Cm`
    /// column also means.
    Esi,
}

impl ForceCoeffsFileFormat {
    /// Detected from the file's name. Any name other than `forceCoeffs.dat` (including the
    /// expected `coefficient.dat`) is treated as the ESI layout.
    pub fn detect(path: &Path) -> Self {
        match path.file_name().and_then(|n| n.to_str()) {
            Some("forceCoeffs.dat") => ForceCoeffsFileFormat::OpenFoam11,
            _ => ForceCoeffsFileFormat::Esi,
        }
    }
}

/// Where Cd, Cl, and the pitching-moment coefficient sit in a coefficient file's data rows
/// (column 0 is the time). Epic KkBQccl / #63: read from the file's own `# Time …` header line,
/// because the real layouts differ from the documented ones — a real OpenFOAM v2406
/// `coefficient.dat` is `Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch CmRoll CmYaw …` (seen on the
/// WSL2 backend), not `Time Cd Cs Cl CmRoll CmPitch` as this module had assumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoeffColumns {
    pub cd: usize,
    pub cl: usize,
    pub cm: usize,
}

impl CoeffColumns {
    /// The columns a `# Time …` header line names: `Cd`, `Cl`, and the pitching moment —
    /// `CmPitch` (v2406) or `Cm` (OpenFOAM 11). `None` for any other line.
    pub fn from_header(line: &str) -> Option<Self> {
        let names: Vec<&str> = line
            .trim_start()
            .strip_prefix('#')?
            .split_whitespace()
            .collect();
        if names.first() != Some(&"Time") {
            return None;
        }
        let at = |name: &str| names.iter().position(|n| *n == name);
        Some(Self {
            cd: at("Cd")?,
            cl: at("Cl")?,
            cm: at("CmPitch").or_else(|| at("Cm"))?,
        })
    }

    /// The layout to assume for rows read before (or without) a header line: the one the real
    /// solver of `format`'s distribution writes.
    pub fn default_for(format: ForceCoeffsFileFormat) -> Self {
        match format {
            // Time Cm Cd Cl Cl(f) Cl(r)
            ForceCoeffsFileFormat::OpenFoam11 => Self {
                cm: 1,
                cd: 2,
                cl: 3,
            },
            // Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch CmRoll CmYaw …
            ForceCoeffsFileFormat::Esi => Self {
                cd: 1,
                cl: 4,
                cm: 7,
            },
        }
    }
}

/// The data rows of `text` as samples, reading each with `columns` — updated by any `# Time …`
/// header line met on the way.
fn parse_rows(text: &str, columns: &mut CoeffColumns) -> Vec<ForceCoeffSample> {
    let mut samples = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if let Some(found) = CoeffColumns::from_header(trimmed) {
                *columns = found;
            }
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        let value = |i: usize| cols.get(i).and_then(|c| c.parse::<f64>().ok());
        let (Some(time), Some(cd), Some(cl), Some(cm)) = (
            value(0),
            value(columns.cd),
            value(columns.cl),
            value(columns.cm),
        ) else {
            continue;
        };
        samples.push(ForceCoeffSample {
            iteration: time as u32,
            cl,
            cd,
            cm,
        });
    }
    samples
}

/// Parses every complete data row in a `forceCoeffs`/`coefficient` output file's text — columns
/// located by the file's own header line, else `format`'s real layout. A final line with no
/// trailing newline may still be mid-write (a cut-off number parses as a wrong value), so it is
/// never read — the same rule `ForceCoeffsTail::poll` applies.
pub fn parse_force_coeffs_text(text: &str, format: ForceCoeffsFileFormat) -> Vec<ForceCoeffSample> {
    let complete = &text[..text.rfind('\n').map(|i| i + 1).unwrap_or(0)];
    parse_rows(complete, &mut CoeffColumns::default_for(format))
}

/// Reads and parses whichever forceCoeffs output file is at `path`, auto-detecting its column
/// layout from the file name (see the module doc).
pub fn read_force_coeffs_samples(path: &Path) -> Option<Vec<ForceCoeffSample>> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(parse_force_coeffs_text(
        &text,
        ForceCoeffsFileFormat::detect(path),
    ))
}

/// TOR-04-PAzJ5Rl: an incremental tail of the forceCoeffs output file. Each `poll` reads only
/// the bytes appended since the last one (from a saved offset), parses only complete lines, and
/// keeps a trailing partial line for next time — so a long run's file is never re-read in full
/// on the UI thread. Until the file exists, the `postProcessing` tree is searched on the first
/// poll and then only every `SEARCH_EVERY_POLLS` polls, not on every frame.
#[derive(Debug, Default)]
pub struct ForceCoeffsTail {
    path: Option<PathBuf>,
    offset: u64,
    partial: String,
    polls_since_search: u32,
    /// The columns the file's header line named (read once it has been tailed).
    columns: Option<CoeffColumns>,
    /// REL-15: a resumed run reads only a file in a start-time folder at least this late.
    pub min_start: Option<f64>,
}

impl ForceCoeffsTail {
    pub const SEARCH_EVERY_POLLS: u32 = 20;

    /// New samples appended since the last call (empty when nothing new arrived). If the file
    /// shrank (rewritten from scratch), `Reset` is returned with every sample in it.
    pub fn poll(&mut self, case_dir: &Path) -> TailUpdate {
        use std::io::{Read, Seek, SeekFrom};
        if self.path.is_none() {
            if self.polls_since_search > 0 && self.polls_since_search < Self::SEARCH_EVERY_POLLS {
                self.polls_since_search += 1;
                return TailUpdate::Appended(Vec::new());
            }
            self.polls_since_search = 1;
            self.path = find_force_coeffs_file_from(case_dir, self.min_start);
        }
        let Some(path) = self.path.clone() else {
            return TailUpdate::Appended(Vec::new());
        };
        let Ok(mut file) = std::fs::File::open(&path) else {
            return TailUpdate::Appended(Vec::new());
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let reset = len < self.offset;
        if reset {
            self.offset = 0;
            self.partial.clear();
            self.columns = None;
        }
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return TailUpdate::Appended(Vec::new());
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return TailUpdate::Appended(Vec::new());
        }
        self.offset += bytes.len() as u64;
        self.partial.push_str(&String::from_utf8_lossy(&bytes));
        // Only whole lines are parsed: the solver may be mid-way through writing the last one.
        let complete_len = self.partial.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let complete: String = self.partial.drain(..complete_len).collect();
        let mut columns = self
            .columns
            .unwrap_or_else(|| CoeffColumns::default_for(ForceCoeffsFileFormat::detect(&path)));
        let samples = parse_rows(&complete, &mut columns);
        self.columns = Some(columns);
        if reset {
            TailUpdate::Reset(samples)
        } else {
            TailUpdate::Appended(samples)
        }
    }
}

/// What one `ForceCoeffsTail::poll` found.
#[derive(Clone, Debug, PartialEq)]
pub enum TailUpdate {
    /// Samples appended after the ones already seen.
    Appended(Vec<ForceCoeffSample>),
    /// The file was rewritten: these are all of its samples, replacing every earlier one.
    Reset(Vec<ForceCoeffSample>),
}

/// Finds the forceCoeffs function object's output file under `case_dir/postProcessing`. Real
/// OpenFOAM nests it under `postProcessing/<functionObjectName>/<startTime>/<file>`; this walks
/// for a file named either `coefficient.dat` (ESI OpenFOAM v2406) or `forceCoeffs.dat`
/// (OpenFOAM 11).
pub fn find_force_coeffs_file(case_dir: &Path) -> Option<PathBuf> {
    find_force_coeffs_file_from(case_dir, None)
}

/// REL-15: like `find_force_coeffs_file`, but a run that wrote several start-time folders
/// (`postProcessing/<name>/0/`, then `.../500/` after a resume) gives the file in the newest
/// one. With `min_start`, only folders whose time is at least that count (a resumed run must
/// not re-read the stopped run's file while its own does not exist yet).
pub fn find_force_coeffs_file_from(case_dir: &Path, min_start: Option<f64>) -> Option<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if matches!(
                path.file_name().and_then(|n| n.to_str()),
                Some("coefficient.dat") | Some("forceCoeffs.dat")
            ) {
                found.push(path);
            }
        }
    }
    let start_of = |path: &PathBuf| {
        path.parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .and_then(|n| n.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let mut found = Vec::new();
    walk(&case_dir.join("postProcessing"), &mut found);
    found
        .into_iter()
        .filter(|p| match min_start {
            Some(min) => start_of(p).is_some_and(|t| t >= min),
            None => true,
        })
        .max_by(|a, b| {
            let (ta, tb) = (
                start_of(a).unwrap_or(f64::MIN),
                start_of(b).unwrap_or(f64::MIN),
            );
            ta.total_cmp(&tb).then_with(|| b.cmp(a))
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitoredQuantity {
    Cl,
    Cd,
    Cm,
}

impl MonitoredQuantity {
    pub fn label(&self) -> &'static str {
        match self {
            MonitoredQuantity::Cl => "Cl",
            MonitoredQuantity::Cd => "Cd",
            MonitoredQuantity::Cm => "Cm",
        }
    }

    pub fn value(&self, sample: &ForceCoeffSample) -> f64 {
        match self {
            MonitoredQuantity::Cl => sample.cl,
            MonitoredQuantity::Cd => sample.cd,
            MonitoredQuantity::Cm => sample.cm,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MON-21.1 read stress test: a writer standing in for the solver appends 10,000 rows to
    /// `forceCoeffs.dat` (each in two pieces, so reads often see half a line) and writes a time
    /// directory every 100 rows (write to a temporary file, then rename over the old one, the
    /// way a file is replaced on disk), while the tail reads the coefficient file and the field
    /// files as fast as it can. The writer sees zero errors (the reads hold no lock that blocks
    /// it — on Windows, std opens files with read, write and delete sharing), and the tail ends
    /// with all 10,000 samples, in order, none malformed.
    #[test]
    fn test_mon_21_1_reading_never_blocks_the_solvers_writes() {
        use std::io::Write;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        const ROWS: u32 = 10_000;
        let case =
            std::env::temp_dir().join(format!("stokesfoam-mon21-stress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&case);
        let out_dir = case.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&out_dir).unwrap();
        let file_path = out_dir.join("forceCoeffs.dat");
        std::fs::write(&file_path, "# Time Cm Cd Cl Cl(f) Cl(r)\n").unwrap();

        let done = Arc::new(AtomicBool::new(false));
        let writer_done = Arc::clone(&done);
        let writer_case = case.clone();
        let writer = std::thread::spawn(move || -> Vec<String> {
            let mut errors = Vec::new();
            let mut file = match std::fs::OpenOptions::new().append(true).open(&file_path) {
                Ok(f) => f,
                Err(e) => return vec![format!("open: {e}")],
            };
            for i in 1..=ROWS {
                let row = format!(
                    "{i}\t0.01\t{}\t0.5\t0.25\t0.25\n",
                    0.02 + f64::from(i) * 1e-6
                );
                let (a, b) = row.split_at(row.len() / 2);
                for piece in [a, b] {
                    if let Err(e) = file.write_all(piece.as_bytes()).and_then(|_| file.flush()) {
                        errors.push(format!("append row {i}: {e}"));
                    }
                }
                if i % 100 == 0 {
                    let dir = writer_case.join(i.to_string());
                    let tmp = dir.join("U.tmp");
                    let result = std::fs::create_dir_all(&dir)
                        .and_then(|_| {
                            std::fs::write(&tmp, format!("internalField uniform ({i} 0 0);\n"))
                        })
                        .and_then(|_| std::fs::rename(&tmp, dir.join("U")))
                        .and_then(|_| std::fs::write(writer_case.join("latest"), i.to_string()));
                    if let Err(e) = result {
                        errors.push(format!("time {i}: {e}"));
                    }
                }
            }
            writer_done.store(true, Ordering::SeqCst);
            errors
        });

        let mut tail = ForceCoeffsTail::default();
        let mut samples = Vec::new();
        let read_field = |case: &Path| {
            // The app's other reader: the newest written time's field file.
            if let Ok(latest) = std::fs::read_to_string(case.join("latest")) {
                let _ = std::fs::read_to_string(case.join(latest.trim()).join("U"));
            }
        };
        loop {
            let finished = done.load(Ordering::SeqCst);
            match tail.poll(&case) {
                TailUpdate::Appended(new) => samples.extend(new),
                TailUpdate::Reset(all) => samples = all,
            }
            read_field(&case);
            if finished {
                // One last read after the writer stopped picks up its final rows.
                if let TailUpdate::Appended(new) = tail.poll(&case) {
                    samples.extend(new);
                }
                break;
            }
        }
        let errors = writer.join().unwrap();
        assert!(
            errors.is_empty(),
            "solver write errors while reading: {errors:?}"
        );
        assert_eq!(samples.len(), ROWS as usize);
        for (k, s) in samples.iter().enumerate() {
            assert_eq!(s.iteration, k as u32 + 1);
            assert_eq!((s.cl, s.cm), (0.5, 0.01));
        }
        let _ = std::fs::remove_dir_all(&case);
    }

    /// TOR-04-PAzJ5Rl / TOR-03-PgMEjaV (#63): a real OpenFOAM v2406 `coefficient.dat` (header
    /// and first row copied from the wing-box validation run) reads Cd, Cl, and CmPitch from the
    /// columns its header names — not from the documented-but-wrong `Time Cd Cs Cl CmRoll
    /// CmPitch` positions, which would have plotted Cd(r) as Cl and Cl(f) as Cm.
    #[test]
    fn test_tor_04_pazj5rl_real_v2406_coefficient_columns_by_header() {
        let text = "# Force and moment coefficients\n# pitchAxis         : (0.000000000000e+00 1.000000000000e+00 0.000000000000e+00)\n#\n# Time              \tCd                  \tCd(f)               \tCd(r)               \tCl                  \tCl(f)               \tCl(r)               \tCmPitch             \tCmRoll              \tCmYaw               \tCs                  \tCs(f)               \tCs(r)               \n1                   \t5.252110243266e-03\t2.642476765530e-03\t2.609633477737e-03\t-1.244528754655e-06\t5.249663877394e-04\t-5.262109164941e-04\t5.255886521167e-04\t1.642164389647e-05\t1.374327798826e-03\t-1.648e-04\t1e-3\t2e-3\t3e-3\n";
        assert_eq!(
            CoeffColumns::from_header(text.lines().nth(3).unwrap()),
            Some(CoeffColumns {
                cd: 1,
                cl: 4,
                cm: 7
            })
        );
        let samples = parse_force_coeffs_text(text, ForceCoeffsFileFormat::Esi);
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].iteration, 1);
        assert_eq!(samples[0].cd, 5.252110243266e-03);
        assert_eq!(samples[0].cl, -1.244528754655e-06);
        assert_eq!(samples[0].cm, 5.255886521167e-04);
    }

    /// A whole-file read never parses a last line the solver is still writing: the previous
    /// complete row is the last sample.
    #[test]
    fn test_whole_file_read_skips_truncated_last_line() {
        let text = "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n2 0.011 0.021 0.0";
        let samples = parse_force_coeffs_text(text, ForceCoeffsFileFormat::OpenFoam11);
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].cl, 0.03);
    }

    /// Without a header line, each format's real column layout is assumed.
    #[test]
    fn test_headerless_rows_use_each_formats_real_layout() {
        let row = "7 1 2 3 4 5 6 7 8\n";
        let esi = parse_force_coeffs_text(row, ForceCoeffsFileFormat::Esi);
        assert_eq!((esi[0].cd, esi[0].cl, esi[0].cm), (1.0, 4.0, 7.0));
        let of11 = parse_force_coeffs_text(row, ForceCoeffsFileFormat::OpenFoam11);
        assert_eq!((of11[0].cm, of11[0].cd, of11[0].cl), (1.0, 2.0, 3.0));
    }

    /// TOR-04-PAzJ5Rl: OpenFOAM 11's `forceCoeffs.dat` layout (`Time Cm Cd Cl Cl(f) Cl(r)`)
    /// parses into exactly matching samples, with the extra trailing columns simply ignored.
    #[test]
    fn test_parse_openfoam11_layout() {
        let text = "\
# Time Cm Cd Cl Cl(f) Cl(r)
1 0.01 0.023 0.045 0.02 0.025
2 0.012 0.021 0.047 0.021 0.026
";
        let samples = parse_force_coeffs_text(text, ForceCoeffsFileFormat::OpenFoam11);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].iteration, 1);
        assert_eq!(samples[0].cm, 0.01);
        assert_eq!(samples[0].cd, 0.023);
        assert_eq!(samples[0].cl, 0.045);
        assert_eq!(samples[1].iteration, 2);
        assert_eq!(samples[1].cl, 0.047);
    }

    /// TOR-04-PAzJ5Rl: ESI OpenFOAM v2406's `coefficient.dat` layout
    /// (`Time Cd Cs Cl CmRoll CmPitch CmYaw`) is parsed with `Cm` read from `CmPitch`, not from
    /// the OpenFOAM 11 column position.
    #[test]
    fn test_parse_esi_layout() {
        let text = "\
# Time Cd Cs Cl CmRoll CmPitch CmYaw
1 0.023 0.0 0.045 0.0 0.01 0.0
2 0.021 0.0 0.047 0.0 0.012 0.0
";
        let samples = parse_force_coeffs_text(text, ForceCoeffsFileFormat::Esi);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].iteration, 1);
        assert_eq!(samples[0].cd, 0.023);
        assert_eq!(samples[0].cl, 0.045);
        assert_eq!(samples[0].cm, 0.01, "Cm must come from CmPitch, not CmRoll");
        assert_eq!(samples[1].cm, 0.012);
    }

    /// `detect` picks OpenFOAM 11's layout only for the exact `forceCoeffs.dat` name; any other
    /// name (including the expected `coefficient.dat`) is treated as the ESI layout.
    #[test]
    fn test_detect_format_from_file_name() {
        assert_eq!(
            ForceCoeffsFileFormat::detect(Path::new("case/postProcessing/f/0/forceCoeffs.dat")),
            ForceCoeffsFileFormat::OpenFoam11
        );
        assert_eq!(
            ForceCoeffsFileFormat::detect(Path::new("case/postProcessing/f/0/coefficient.dat")),
            ForceCoeffsFileFormat::Esi
        );
    }

    /// `read_force_coeffs_samples` auto-detects the format from the real file name on disk.
    #[test]
    fn test_read_force_coeffs_samples_detects_format_from_real_file() {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-force-coeffs-detect-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("forceCoeffs.dat");
        std::fs::write(&path, "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n").unwrap();

        let samples = read_force_coeffs_samples(&path).expect("should read");
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].cm, 0.01);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `find_force_coeffs_file` walks nested postProcessing directories to find either the ESI
    /// or the OpenFOAM 11 output file name, mirroring the real nested
    /// `<functionObjectName>/<startTime>/<file>` layout.
    #[test]
    fn test_find_force_coeffs_file_walks_nested_directories() {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-force-coeffs-find-test-{}",
            std::process::id()
        ));
        let nested = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("coefficient.dat"), "# header\n1 0.0 0.0 0.0\n").unwrap();

        let found = find_force_coeffs_file(&dir).expect("should find the file");
        assert_eq!(found, nested.join("coefficient.dat"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_force_coeffs_file_also_finds_openfoam11_name() {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-force-coeffs-find-of11-test-{}",
            std::process::id()
        ));
        let nested = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("forceCoeffs.dat"), "# header\n1 0.0 0.0 0.0\n").unwrap();

        let found = find_force_coeffs_file(&dir).expect("should find the file");
        assert_eq!(found, nested.join("forceCoeffs.dat"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// REL-15: a resumed run's own start-time folder wins over the stopped run's, and with
    /// `min_start` the stopped run's file is never picked.
    #[test]
    fn test_rel_15_find_force_coeffs_file_prefers_the_newest_start_folder() {
        let dir = std::env::temp_dir().join(format!("stokesfoam-fc-rel15-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for t in ["0", "500", "60"] {
            let sub = dir.join("postProcessing/forceCoeffs").join(t);
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("coefficient.dat"), "").unwrap();
        }
        let found = find_force_coeffs_file(&dir).unwrap();
        assert!(
            found.ends_with("forceCoeffs/500/coefficient.dat"),
            "{found:?}"
        );
        assert_eq!(find_force_coeffs_file_from(&dir, Some(600.0)), None);
        let found = find_force_coeffs_file_from(&dir, Some(500.0)).unwrap();
        assert!(
            found.ends_with("forceCoeffs/500/coefficient.dat"),
            "{found:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_force_coeffs_file_returns_none_when_absent() {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-force-coeffs-missing-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(find_force_coeffs_file(&dir), None);
    }

    #[test]
    fn test_monitored_quantity_value_selects_the_right_field() {
        let sample = ForceCoeffSample {
            iteration: 1,
            cl: 1.0,
            cd: 2.0,
            cm: 3.0,
        };
        assert_eq!(MonitoredQuantity::Cl.value(&sample), 1.0);
        assert_eq!(MonitoredQuantity::Cd.value(&sample), 2.0);
        assert_eq!(MonitoredQuantity::Cm.value(&sample), 3.0);
    }

    /// TOR-04-PAzJ5Rl: the tail reads only appended bytes, holds a half-written last line back
    /// until it is complete, and restarts cleanly when the file is rewritten shorter.
    #[test]
    fn test_tail_reads_only_appended_complete_lines() {
        let dir = std::env::temp_dir().join(format!(
            "stokesfoam-force-coeffs-tail-{}",
            std::process::id()
        ));
        let post = dir.join("postProcessing/forceCoeffs1/0");
        std::fs::create_dir_all(&post).unwrap();
        let file = post.join("forceCoeffs.dat");
        std::fs::write(&file, "# Time Cm Cd Cl\n1 0.01 0.02 0.03\n2 0.0").unwrap();

        let mut tail = ForceCoeffsTail::default();
        let TailUpdate::Appended(first) = tail.poll(&dir) else {
            panic!("expected appended samples");
        };
        assert_eq!(first.len(), 1, "the half-written row 2 is held back");
        assert_eq!(first[0].iteration, 1);

        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        std::io::Write::write_all(&mut f, b"12 0.019 0.031\n").unwrap();
        drop(f);
        let TailUpdate::Appended(second) = tail.poll(&dir) else {
            panic!("expected appended samples");
        };
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].iteration, 2);
        assert_eq!(second[0].cd, 0.019);
        assert_eq!(tail.poll(&dir), TailUpdate::Appended(Vec::new()));

        std::fs::write(&file, "# Time Cm Cd Cl\n1 0.5 0.6 0.7\n").unwrap();
        let TailUpdate::Reset(all) = tail.poll(&dir) else {
            panic!("a shorter file is a rewrite");
        };
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].cd, 0.6);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
