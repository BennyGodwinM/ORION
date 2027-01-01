//! ORN-C-011 / MIL-03: the provenance every ORION export carries — the tool and its version,
//! the OpenFOAM flavour and version that made the results, whether ORION judged them
//! converged, and the SHA-256 of each source file the export read. One rule for every export
//! (`export-polar`, `export-loads`, `export-alder`), so no format invents its own.

use std::path::Path;

/// The ORION version that writes an export (the workspace `Cargo.toml` version).
pub const ORION_VERSION: &str = env!("CARGO_PKG_VERSION");

/// One source file an export read, by its path relative to the case folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// What the file contributed (for example `coefficients`).
    pub covers: String,
    /// `/`-separated path relative to the case folder.
    pub path: String,
    pub sha256: String,
}

impl SourceFile {
    /// Hashes `file` (inside `case_dir`) as the source of `covers`.
    pub fn read(case_dir: &Path, covers: &str, file: &Path) -> Result<SourceFile, String> {
        Ok(SourceFile {
            covers: covers.into(),
            path: rel_path(case_dir, file),
            sha256: post_processing::provenance::file_sha256(file)?,
        })
    }

    /// `covers: path sha256 <hash>`, for a `# ` comment line.
    pub fn comment(&self) -> String {
        format!(
            // not-ui-text: CSV comment line of an exported file
            "source {}: {} sha256 {}",
            self.covers, self.path, self.sha256
        )
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({"covers": self.covers, "path": self.path, "sha256": self.sha256})
    }
}

/// The OpenFOAM that made a case's results, from its solver log header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFoamIdentity {
    /// `v2406` (ESI) or `11` (Foundation).
    pub version: String,
    /// `esi` or `openfoam_org` (the names ALDER's orion-to-alder schema uses).
    pub flavour: &'static str,
}

impl OpenFoamIdentity {
    /// From the first solver log in `case_dir` that names a version; `None` without one.
    pub fn from_case(case_dir: &Path) -> Option<OpenFoamIdentity> {
        post_processing::provenance::openfoam_version_from_logs(case_dir)
            .map(|raw| Self::from_log_text(&raw))
    }

    /// The version and flavour a log header's version text names. ESI (OpenCFD) logs read
    /// `Version: v2406` or, in their `Build` line, `... OPENFOAM=2406 ...`; Foundation logs read
    /// `11` or `11-abc`.
    pub fn from_log_text(raw: &str) -> OpenFoamIdentity {
        let (version, flavour) = version_and_flavour(raw);
        OpenFoamIdentity { version, flavour }
    }

    /// `openfoam: v2406 (esi)`, or `openfoam: unknown (...)` for `None`.
    pub fn comment(id: Option<&OpenFoamIdentity>) -> String {
        match id {
            // not-ui-text: CSV comment line of an exported file
            Some(id) => format!("openfoam: {} ({})", id.version, id.flavour),
            // not-ui-text: CSV comment line of an exported file
            None => "openfoam: unknown (no solver log names a version)".into(),
        }
    }
}

/// `path` as `/`-separated text relative to the case folder.
pub fn rel_path(case_dir: &Path, path: &Path) -> String {
    path.strip_prefix(case_dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// See [`OpenFoamIdentity::from_log_text`].
pub fn version_and_flavour(raw: &str) -> (String, &'static str) {
    let raw = raw.trim();
    if let Some(rest) = raw.split("OPENFOAM=").nth(1) {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return (format!("v{digits}"), "esi");
        }
    }
    if raw.starts_with(['v', 'V']) {
        return (raw.to_string(), "esi");
    }
    (raw.to_string(), "openfoam_org")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_versions_name_their_flavour() {
        assert_eq!(version_and_flavour("v2406"), ("v2406".into(), "esi"));
        assert_eq!(
            version_and_flavour("Build : _abc-1 OPENFOAM=2406 patch=0"),
            ("v2406".into(), "esi")
        );
        assert_eq!(version_and_flavour("11"), ("11".into(), "openfoam_org"));
        assert_eq!(
            OpenFoamIdentity::comment(Some(&OpenFoamIdentity::from_log_text("11-abc"))),
            "openfoam: 11-abc (openfoam_org)"
        );
        assert!(OpenFoamIdentity::comment(None).contains("unknown"));
    }

    #[test]
    fn a_source_file_is_hashed_by_its_case_relative_path() {
        let dir = std::env::temp_dir().join(format!("orion-prov-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("system")).unwrap();
        let file = dir.join("system").join("controlDict");
        std::fs::write(&file, b"abc").unwrap();
        let s = SourceFile::read(&dir, "reference", &file).unwrap();
        assert_eq!(s.path, "system/controlDict");
        // SHA-256("abc")
        assert_eq!(
            s.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(s
            .comment()
            .starts_with("source reference: system/controlDict sha256 ba78"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
