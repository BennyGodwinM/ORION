//! INT-18: store large field data in a compressed format, and remove nothing without consent.
//!
//! The files of every time folder except the first (the initial conditions the user edits) and
//! the latest valid one (the time a resume starts from) are gzip-compressed one by one, in the
//! form OpenFOAM itself reads (`p.gz` beside no `p`; `writeCompression on` writes the same
//! form). Each plain file is removed only after its `.gz` has been written whole and read back
//! to the same bytes, so a full disk or a crash leaves the plain file in place. Nothing is
//! changed by `plan`; `compress` and `restore` are called only after the user agrees.
//! `restore` expands every `.gz` of a time folder back to the plain file the same way.

use crate::session::time_dirs;
use crate::storage::{latest_valid_time, processor_dirs};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// A file smaller than this is not worth compressing (a boundary-only field, `uniform/time`).
pub const MIN_FILE_BYTES: u64 = 4096;

/// One file a compression would replace.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedFile {
    /// Relative to the case folder, with `/` separators (`0.5/p`, `processor0/0.5/U`).
    pub relative: String,
    pub bytes: u64,
}

/// What a compression would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub files: Vec<PlannedFile>,
    /// The time folders the files are in (case and processor folders alike), oldest first.
    pub times: Vec<String>,
}

impl Plan {
    pub fn plain_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }
}

/// What a compression or restore did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub files: usize,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

fn roots(case_dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![case_dir.to_path_buf()];
    roots.extend(processor_dirs(case_dir));
    roots
}

fn relative(case_dir: &Path, path: &Path) -> String {
    path.strip_prefix(case_dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The files of the case's time folders that a compression would replace.
pub fn plan(case_dir: &Path) -> Plan {
    let latest = latest_valid_time(case_dir);
    let mut plan = Plan::default();
    let mut first: Option<f64> = None;
    for root in roots(case_dir) {
        for (v, _) in time_dirs(&root) {
            first = Some(first.map_or(v, |f: f64| f.min(v)));
        }
    }
    let mut times = Vec::new();
    for root in roots(case_dir) {
        let mut dirs = time_dirs(&root);
        dirs.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (value, name) in dirs {
            if Some(value) == first || latest.as_deref() == Some(name.as_str()) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(root.join(&name)) else {
                continue;
            };
            let mut any = false;
            let mut files: Vec<_> = entries.flatten().collect();
            files.sort_by_key(|e| e.file_name());
            for e in files {
                let path = e.path();
                let Ok(meta) = e.metadata() else { continue };
                let is_gz = path.extension().is_some_and(|x| x == "gz");
                if meta.is_file() && !is_gz && meta.len() >= MIN_FILE_BYTES {
                    plan.files.push(PlannedFile {
                        relative: relative(case_dir, &path),
                        bytes: meta.len(),
                    });
                    any = true;
                }
            }
            if any && !times.contains(&(value, name.clone())) {
                times.push((value, name));
            }
        }
    }
    times.sort_by(|a, b| a.0.total_cmp(&b.0));
    plan.times = times.into_iter().map(|t| t.1).collect();
    plan
}

/// The path of a plan entry, refused when it leaves the case folder.
fn resolve(case_dir: &Path, relative: &str) -> Result<PathBuf, String> {
    if relative.is_empty()
        || relative.starts_with('/')
        || relative
            .split(['/', '\\'])
            .any(|p| p == ".." || p.contains(':'))
    {
        return Err(ui_text::tr!(
            "run_control.compression.is_not_inside_the_case_folder",
            relative = relative
        ));
    }
    Ok(case_dir.join(relative))
}

fn gz_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".gz");
    PathBuf::from(s)
}

fn temp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".orion-tmp");
    PathBuf::from(s)
}

/// Whether two readers give the same bytes.
fn same_bytes(mut a: impl Read, mut b: impl Read) -> std::io::Result<bool> {
    let mut x = vec![0u8; 1 << 16];
    let mut y = vec![0u8; 1 << 16];
    loop {
        let n = read_full(&mut a, &mut x)?;
        let m = read_full(&mut b, &mut y)?;
        if n != m || x[..n] != y[..m] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

fn read_full(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        let n = r.read(&mut buf[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    Ok(got)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Compresses `src` to `dest`, checks the result reads back to the same bytes, then removes
/// `src`. On any failure `dest` and the temporary file are removed and `src` is untouched.
fn replace_file(src: &Path, dest: &Path, compress: bool) -> Result<(), String> {
    let tmp = temp_path(dest);
    let result = (|| -> Result<(), String> {
        let name = name_of(src);
        let read_err = |e: std::io::Error| {
            ui_text::tr!(
                "run_control.compression.could_not_be_read_check_that",
                name = name,
                e = e
            )
        };
        let write_err = |e: std::io::Error| {
            ui_text::tr!(
                "run_control.compression.could_not_be_written_free_some",
                name = name,
                e = e
            )
        };
        let mut input = std::fs::File::open(src).map_err(read_err)?;
        let output = std::fs::File::create(&tmp).map_err(write_err)?;
        if compress {
            let mut enc = GzEncoder::new(output, Compression::default());
            std::io::copy(&mut input, &mut enc).map_err(write_err)?;
            enc.finish()
                .and_then(|mut f| f.flush())
                .map_err(write_err)?;
        } else {
            let mut dec = GzDecoder::new(input);
            let mut output = output;
            std::io::copy(&mut dec, &mut output).map_err(read_err)?;
            output.flush().map_err(write_err)?;
        }
        // Read both back and compare.
        let plain_path = if compress { src } else { &tmp };
        let gz_file = if compress { &tmp } else { src };
        let ok = same_bytes(
            std::fs::File::open(plain_path).map_err(read_err)?,
            GzDecoder::new(std::fs::File::open(gz_file).map_err(read_err)?),
        )
        .map_err(read_err)?;
        if !ok {
            return Err(ui_text::tr!(
                "run_control.compression.did_not_read_back_to_the",
                name = name
            ));
        }
        std::fs::rename(&tmp, dest).map_err(write_err)?;
        std::fs::remove_file(src).map_err(write_err)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Compresses the files of `plan`. Stops at the first problem, leaving the files done so far
/// compressed and the rest plain (each file is replaced whole or not at all).
pub fn compress(case_dir: &Path, plan: &Plan) -> Result<Outcome, String> {
    let mut out = Outcome::default();
    for f in &plan.files {
        let src = resolve(case_dir, &f.relative)?;
        let Ok(meta) = std::fs::metadata(&src) else {
            // Gone since the plan was made: nothing to replace.
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let dest = gz_path(&src);
        replace_file(&src, &dest, true)?;
        out.files += 1;
        out.bytes_before += meta.len();
        out.bytes_after += std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    }
    Ok(out)
}

/// The `.gz` files of the case's time folders (case and processor folders alike).
pub fn compressed_files(case_dir: &Path) -> Vec<PlannedFile> {
    let mut out = Vec::new();
    for root in roots(case_dir) {
        for (_, name) in time_dirs(&root) {
            let Ok(entries) = std::fs::read_dir(root.join(&name)) else {
                continue;
            };
            let mut files: Vec<_> = entries.flatten().collect();
            files.sort_by_key(|e| e.file_name());
            for e in files {
                let path = e.path();
                let Ok(meta) = e.metadata() else { continue };
                if meta.is_file() && path.extension().is_some_and(|x| x == "gz") {
                    out.push(PlannedFile {
                        relative: relative(case_dir, &path),
                        bytes: meta.len(),
                    });
                }
            }
        }
    }
    out
}

/// Expands every `.gz` file of the case's time folders back to the plain file.
pub fn restore(case_dir: &Path) -> Result<Outcome, String> {
    let mut out = Outcome::default();
    for f in compressed_files(case_dir) {
        let src = resolve(case_dir, &f.relative)?;
        let dest = src.with_extension("");
        if dest.exists() {
            return Err(ui_text::tr!(
                "run_control.compression.exists_beside_remove_one_of_them",
                dest = relative(case_dir, &dest),
                relative = f.relative
            ));
        }
        replace_file(&src, &dest, false)?;
        out.files += 1;
        out.bytes_before += f.bytes;
        out.bytes_after += std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(seed: u32, cells: usize) -> String {
        let mut s = String::from("FoamFile\n{\n    version 2.0;\n    format ascii;\n    class volScalarField;\n    object p;\n}\ninternalField   nonuniform List<scalar>\n");
        s.push_str(&format!("{cells}\n(\n"));
        for i in 0..cells {
            s.push_str(&format!(
                "{:.6}\n",
                ((i as u32 * 7 + seed) % 1000) as f64 / 37.0
            ));
        }
        s.push_str(")\n;\n\n// ************************************************************************* //\n");
        s
    }

    /// A case with times 0, 100, 200, 300 in the case folder and in `processor0`.
    fn make_case(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-int18-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for root in [dir.clone(), dir.join("processor0")] {
            for (i, t) in ["0", "100", "200", "300"].iter().enumerate() {
                let d = root.join(t);
                std::fs::create_dir_all(d.join("uniform")).unwrap();
                std::fs::write(d.join("p"), field(i as u32, 3000)).unwrap();
                std::fs::write(d.join("U"), field(i as u32 + 9, 3000)).unwrap();
                std::fs::write(d.join("tiny"), "a\n").unwrap();
                std::fs::write(d.join("uniform/time"), "x\n").unwrap();
            }
        }
        dir
    }

    fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    out.push((relative(base, &p), std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn test_int_18_plan_keeps_first_and_latest_times_and_changes_nothing() {
        let dir = make_case("plan");
        let before = snapshot(&dir);
        let p = plan(&dir);
        // Times 100 and 200, files p and U, in the case and processor0 folders.
        assert_eq!(p.times, vec!["100", "200"]);
        let names: Vec<&str> = p.files.iter().map(|f| f.relative.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "100/U",
                "100/p",
                "200/U",
                "200/p",
                "processor0/100/U",
                "processor0/100/p",
                "processor0/200/U",
                "processor0/200/p"
            ]
        );
        assert!(p.plain_bytes() > 8 * 4096);
        assert_eq!(snapshot(&dir), before, "a plan changes nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_int_18_compressed_case_uses_less_disk_and_restores_byte_for_byte() {
        let dir = make_case("round");
        let before = snapshot(&dir);
        let plain_total: usize = before.iter().map(|f| f.1.len()).sum();
        let p = plan(&dir);
        let out = compress(&dir, &p).unwrap();
        assert_eq!(out.files, 8);
        assert!(out.bytes_after < out.bytes_before / 2, "{out:?}");
        let after = snapshot(&dir);
        let compressed_total: usize = after.iter().map(|f| f.1.len()).sum();
        assert!(
            compressed_total < plain_total,
            "{compressed_total} {plain_total}"
        );
        assert!(after.iter().any(|f| f.0 == "100/p.gz"));
        assert!(!after.iter().any(|f| f.0 == "100/p"));
        // The first and latest times and the small files are untouched.
        for keep in ["0/p", "300/p", "300/U", "100/tiny", "100/uniform/time"] {
            assert!(after.iter().any(|f| f.0 == keep), "{keep}");
        }
        assert!(!after.iter().any(|f| f.0.ends_with(".orion-tmp")));
        // A second plan finds nothing left to compress.
        assert!(plan(&dir).files.is_empty());
        let r = restore(&dir).unwrap();
        assert_eq!(r.files, 8);
        assert_eq!(snapshot(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_int_18_a_plan_that_leaves_the_case_folder_is_refused_and_nothing_changes() {
        let dir = make_case("escape");
        let before = snapshot(&dir);
        let mut p = plan(&dir);
        p.files.push(PlannedFile {
            relative: "../outside/file".to_string(),
            bytes: 9999,
        });
        let e = compress(&dir, &p).unwrap_err();
        assert!(e.contains("not inside the case folder"), "{e}");
        // The files before it were compressed whole; restoring brings every byte back.
        restore(&dir).unwrap();
        assert_eq!(snapshot(&dir), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_int_18_restore_refuses_when_the_plain_file_exists() {
        let dir = make_case("both");
        compress(&dir, &plan(&dir)).unwrap();
        std::fs::write(dir.join("100/p"), "other").unwrap();
        let e = restore(&dir).unwrap_err();
        assert!(e.contains("100/p exists beside 100/p.gz"), "{e}");
        assert!(dir.join("100/p.gz").exists(), "nothing was removed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
