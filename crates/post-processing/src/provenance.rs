//! MIL-03: the configuration identity every export carries — the ORION version and build, the
//! OpenFOAM distribution and version, the WSL2 distribution, and a SHA-256 of the case input
//! files — so an exported report, plot or table can be tied to exactly what produced it.

use sha2::{Digest, Sha256};
use std::path::Path;

/// The case folders whose files are the case's inputs, hashed in this order.
pub const INPUT_FOLDERS: [&str; 3] = ["0", "constant", "system"];

/// SHA-256 (lower-case hex) of the case's input files: every file under `0/`, `constant/`
/// (the mesh included) and `system/`, in path order. Each file adds its relative path with
/// `/` separators, a NUL byte, its length as 8 little-endian bytes, then its bytes, so a
/// renamed, moved or edited file changes the hash. Results, logs and processor folders are
/// not inputs and are left out. `Err` names the folder that could not be read.
pub fn case_inputs_sha256(case_dir: &Path) -> Result<String, String> {
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    fn walk(
        dir: &Path,
        rel: &str,
        out: &mut Vec<(String, std::path::PathBuf)>,
    ) -> Result<(), String> {
        let entries = std::fs::read_dir(dir).map_err(|e| {
            ui_text::tr!(
                "post_processing.provenance.could_not_list",
                rel = rel,
                e = e
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                ui_text::tr!(
                    "post_processing.provenance.could_not_list",
                    rel = rel,
                    e = e
                )
            })?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let child = format!("{rel}/{name}");
            if path.is_dir() {
                walk(&path, &child, out)?;
            } else {
                out.push((child, path));
            }
        }
        Ok(())
    }
    let mut found = false;
    for folder in INPUT_FOLDERS {
        let dir = case_dir.join(folder);
        if dir.is_dir() {
            found = true;
            walk(&dir, folder, &mut files)?;
        }
    }
    if !found {
        return Err(ui_text::tr!("post_processing.provenance.the_case_has_no_0_constant").into());
    }
    files.sort();
    let mut hasher = Sha256::new();
    for (rel, path) in &files {
        let bytes = std::fs::read(path).map_err(|e| {
            ui_text::tr!(
                "post_processing.provenance.could_not_read",
                rel = rel,
                e = e
            )
        })?;
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// MIL-03: the identity of a study's configuration. `inputs_sha256` is one hash over every
/// case folder's inputs (the case folder name, a NUL byte, and that case's
/// `case_inputs_sha256`, in the order given), so a one-character change in any case's input file
/// changes it. A case whose inputs cannot be hashed makes the whole hash "not computed" and names
/// the case.
pub fn study_inputs_sha256(study_dir: &Path, folders: &[String]) -> Result<String, String> {
    if folders.is_empty() {
        return Err(
            ui_text::tr!("post_processing.provenance.the_study_has_no_case_folders").into(),
        );
    }
    let mut hasher = Sha256::new();
    for folder in folders {
        let hash = case_inputs_sha256(&study_dir.join(folder))
            .map_err(|e| ui_text::tr!("post_processing.provenance.case", folder = folder, e = e))?;
        hasher.update(folder.as_bytes());
        hasher.update([0u8]);
        hasher.update(hash.as_bytes());
        hasher.update(*b"\n");
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// SHA-256 (lower-case hex) of one file's bytes. `Err` names the problem and the file.
pub fn file_sha256(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        ui_text::tr!(
            "post_processing.provenance.could_not_read_2",
            value = name.unwrap_or_default(),
            e = e
        )
    })?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The identity of the configuration that made an export.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigIdentity {
    /// e.g. "0.1.0".
    pub orion_version: String,
    /// The build identifier (the source commit, or "unknown").
    pub build_id: String,
    /// e.g. "OpenFOAM 11 (from the solver log)"; `None` when unknown.
    pub openfoam: Option<String>,
    /// e.g. "Ubuntu"; `None` when unknown.
    pub wsl_distribution: Option<String>,
    /// `case_inputs_sha256`, or why it could not be computed.
    pub inputs_sha256: Result<String, String>,
}

impl ConfigIdentity {
    /// One line per identity field, for a text report or a `# `-commented CSV header.
    pub fn lines(&self) -> Vec<String> {
        vec![
            ui_text::tr!("post_processing.provenance.configuration_identity").to_string(),
            ui_text::tr!(
                "post_processing.provenance.orion_v_build",
                orion_version = self.orion_version,
                build_id = self.build_id
            ),
            ui_text::tr!(
                "post_processing.provenance.openfoam",
                tr = self
                    .openfoam
                    .as_deref()
                    .unwrap_or(ui_text::tr!("post_processing.provenance.not_recorded"))
            ),
            ui_text::tr!(
                "post_processing.provenance.wsl2_distribution",
                tr = self
                    .wsl_distribution
                    .as_deref()
                    .unwrap_or(ui_text::tr!("post_processing.provenance.not_recorded"))
            ),
            match &self.inputs_sha256 {
                Ok(hash) => ui_text::tr!(
                    "post_processing.provenance.case_inputs_sha_256_0_constant",
                    hash = hash
                ),
                Err(why) => ui_text::tr!(
                    "post_processing.provenance.case_inputs_sha_256_not_computed",
                    why = why
                ),
            },
        ]
    }

    /// The identity as JSON (`null` for an unknown field).
    pub fn to_json(&self) -> String {
        let q = |s: &str| {
            let mut out = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
            out
        };
        let opt = |o: &Option<String>| o.as_deref().map(q).unwrap_or_else(|| "null".into());
        format!(
            "{{\"orion_version\": {}, \"build_id\": {}, \"openfoam\": {}, \"wsl_distribution\": {}, \"case_inputs_sha256\": {}}}",
            q(&self.orion_version),
            q(&self.build_id),
            opt(&self.openfoam),
            opt(&self.wsl_distribution),
            self.inputs_sha256
                .as_deref()
                .map(q)
                .unwrap_or_else(|_| "null".into()),
        )
    }
}

/// The OpenFOAM version in the header of the first solver log (`log.*`, name order) that names
/// one (`Version:` for v2406, `Build  :` for OpenFOAM 11), e.g. "11-abc" or "v2406".
pub fn openfoam_version_from_logs(case_dir: &Path) -> Option<String> {
    let mut logs: Vec<_> = std::fs::read_dir(case_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                // A headless sweep writes `run.log`, a GUI run `run-<n>-<pid>.log` beside
                // the OpenFOAM-style `log.<solver>`.
                .is_some_and(|n| {
                    n.starts_with("log.") || (n.starts_with("run") && n.ends_with(".log"))
                })
        })
        .collect();
    // `log.*` sorts before `run*.log`, so OpenFOAM's own logs are read first.
    logs.sort();
    logs.iter().find_map(|p| {
        let text = std::fs::read_to_string(p).ok()?;
        text.lines().take(40).find_map(|l| {
            let l = l.trim();
            // not-ui-text: matched against the solver log banner
            ["Version:", "Build  :", "Build:"].iter().find_map(|k| {
                l.strip_prefix(k)
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-prov-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (f, t) in [
            ("system/controlDict", "application simpleFoam;\n"),
            ("constant/polyMesh/points", "3\n(\n(0 0 0)\n)\n"),
            ("0/U", "internalField uniform (1 0 0);\n"),
        ] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        dir
    }

    /// MIL-03: a one-character change in an input changes the hash; results and logs do not.
    #[test]
    fn mil_03_hash_tracks_inputs_only() {
        let dir = case("hash");
        let a = case_inputs_sha256(&dir).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(a, case_inputs_sha256(&dir).unwrap());
        std::fs::create_dir_all(dir.join("postProcessing/x")).unwrap();
        std::fs::write(dir.join("postProcessing/x/f.dat"), "1 2 3\n").unwrap();
        std::fs::write(dir.join("log.simpleFoam"), "Build  : 11-abc\n").unwrap();
        std::fs::create_dir_all(dir.join("100")).unwrap();
        std::fs::write(dir.join("100/U"), "x").unwrap();
        assert_eq!(a, case_inputs_sha256(&dir).unwrap());
        std::fs::write(dir.join("0/U"), "internalField uniform (2 0 0);\n").unwrap();
        let b = case_inputs_sha256(&dir).unwrap();
        assert_ne!(a, b);
        // Moving a file changes it too.
        std::fs::rename(dir.join("0/U"), dir.join("0/V")).unwrap();
        assert_ne!(b, case_inputs_sha256(&dir).unwrap());
        assert_eq!(openfoam_version_from_logs(&dir).as_deref(), Some("11-abc"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(case_inputs_sha256(&dir).is_err());
    }

    /// A headless sweep's case has only `run.log`: its banner still names the OpenFOAM build.
    #[test]
    fn openfoam_version_is_read_from_a_headless_run_log() {
        let dir = std::env::temp_dir().join(format!("orion-prov-runlog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(openfoam_version_from_logs(&dir), None);
        std::fs::write(
            dir.join("run.log"),
            "Build  : _1653fa08-20260127 OPENFOAM=2406\n",
        )
        .unwrap();
        assert_eq!(
            openfoam_version_from_logs(&dir).as_deref(),
            Some("_1653fa08-20260127 OPENFOAM=2406")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn identity_lines_and_json_name_all_four_fields() {
        let id = ConfigIdentity {
            orion_version: "0.1.0".into(),
            build_id: "abc123".into(),
            openfoam: Some("OpenFOAM 11".into()),
            wsl_distribution: Some("Ubuntu".into()),
            inputs_sha256: Ok("ff".repeat(32)),
        };
        let lines = id.lines().join("\n");
        for part in [
            "v0.1.0",
            "abc123",
            "OpenFOAM 11",
            "Ubuntu",
            &"ff".repeat(32),
        ] {
            assert!(lines.contains(part), "{lines}");
        }
        let json = id.to_json();
        assert!(json.contains("\"wsl_distribution\": \"Ubuntu\""), "{json}");
        let unknown = ConfigIdentity {
            openfoam: None,
            wsl_distribution: None,
            inputs_sha256: Err("no case".into()),
            ..id
        };
        assert!(unknown.lines().join("\n").contains("not recorded"));
        assert!(unknown.to_json().contains("\"openfoam\": null"));
    }
}
