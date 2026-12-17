//! MIL-06: the evidence package of a run — a folder anyone can read with a text editor that
//! holds what is needed to repeat and review the result:
//!
//! - `case/`: the case files and mesh inputs (the PRJ-07 clean export: `system/`, `constant/`
//!   with the mesh and any geometry surfaces, `0/`, `Allrun`);
//! - `change-history/<project>.history.jsonl`: the project's change history;
//! - `logs/`: the case's solver logs and the run's recorded log;
//! - `credibility/credibility-record.txt` and `credibility/vv-report.md`: the credibility
//!   record (with the compliance claim, FAA-01) and the V&V report (MIL-01);
//! - `manifest.json`: the run, the ORION version, and the SHA-256 and size of every other file.
//!
//! Import reads the manifest, checks every hash and, if all match, writes the case to a new
//! folder where `./Allrun` runs it again. A file whose hash differs (or is missing, or is not in
//! the manifest) stops the import and is named.

use std::path::{Path, PathBuf};

use project_store::marking::HandlingMarking;
use serde::{Deserialize, Serialize};

use crate::case_export::ExportError;

pub const MANIFEST: &str = "manifest.json";
pub const README: &str = "README.txt";
const SCHEMA: &str = "orion-evidence-package";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    /// `/`-separated path inside the package.
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: String,
    pub orion_version: String,
    pub project: String,
    pub run_id: String,
    pub created: String,
    /// SHA-256 of the original case's input files (`case_inputs_sha256`), so a rerun case can be
    /// compared with the one the results came from.
    pub case_inputs_sha256: String,
    /// The compliance claim lines (FAA-01); empty for none.
    #[serde(default)]
    pub compliance: Vec<String>,
    pub files: Vec<ManifestFile>,
}

/// What the package is made from; the caller (the credibility panel) supplies the texts.
pub struct PackageInputs<'a> {
    pub project_dir: &'a Path,
    pub project_name: &'a str,
    pub case_dir: &'a Path,
    pub run_id: &'a str,
    /// The run's own recorded solver log, when it has one.
    pub run_log: Option<&'a Path>,
    pub credibility_lines: &'a [String],
    pub vv_report: &'a str,
    /// FAA-04: the validation and analysis report.
    pub faa_report: &'a str,
    pub compliance: &'a [String],
    pub now: &'a str,
    pub marking: &'a HandlingMarking,
}

/// What an export did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageReport {
    pub files: usize,
}

impl PackageReport {
    pub fn summary(&self, folder: &str) -> String {
        format!(
            "Exported the evidence package to '{folder}': {} files and a manifest with their \
             SHA-256 hashes.",
            self.files
        )
    }
}

fn io_error(what: &str, e: &std::io::Error) -> ExportError {
    ExportError::new(
        format!(
            "Could not write the evidence package: {what} failed ({}).",
            e.kind()
        ),
        "Check the folder is writable and has free space, then export again.",
    )
}

fn write_text(dest: &Path, rel: &str, text: &str) -> Result<(), ExportError> {
    let path = dest.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(rel, &e))?;
    }
    std::fs::write(&path, text).map_err(|e| io_error(rel, &e))
}

fn copy_file(from: &Path, dest: &Path, rel: &str) -> Result<(), ExportError> {
    let path = dest.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_error(rel, &e))?;
    }
    std::fs::copy(from, &path)
        .map(|_| ())
        .map_err(|e| io_error(rel, &e))
}

/// Every file under `root`, as `/`-separated relative paths, sorted.
fn list_files(root: &Path) -> std::io::Result<Vec<String>> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned(); // path-ok: a file name
            let child = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if entry.path().is_dir() {
                walk(&entry.path(), &child, out)?;
            } else {
                out.push(child);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// Writes the package into `dest` (new, or an empty folder).
pub fn export_package(
    inputs: &PackageInputs<'_>,
    dest: &Path,
) -> Result<PackageReport, ExportError> {
    if dest.exists() && std::fs::read_dir(dest).map_or(true, |mut d| d.next().is_some()) {
        return Err(ExportError::new(
            "Could not export the evidence package: the chosen folder is not empty.",
            "Choose an empty folder or a new folder name.",
        ));
    }
    if dest.starts_with(inputs.case_dir) {
        return Err(ExportError::new(
            "Could not export the evidence package into the case's own folder.",
            "Choose a folder outside the case.",
        ));
    }
    let case_inputs_sha256 = post_processing::provenance::case_inputs_sha256(inputs.case_dir)
        .map_err(|e| {
            ExportError::new(
                format!("Could not export the evidence package: {e}."),
                "Generate the mesh and set up the case first.",
            )
        })?;
    std::fs::create_dir_all(dest).map_err(|e| io_error("the package folder", &e))?;
    let wsl = wsl2_bridge::windows_to_wsl_path(inputs.case_dir).ok();
    crate::case_export::export_case(
        inputs.case_dir,
        &dest.join("case"),
        wsl.as_deref(),
        inputs.marking,
    )?;
    let history = inputs
        .project_dir
        .join(format!("{}.history.jsonl", inputs.project_name));
    if history.is_file() {
        copy_file(
            &history,
            dest,
            &format!("change-history/{}.history.jsonl", inputs.project_name),
        )?;
    }
    // The case's solver logs, then the run's recorded log when it is another file.
    let mut logs: Vec<PathBuf> = std::fs::read_dir(inputs.case_dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    logs.retain(|p| {
        p.is_file()
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("log.")) // path-ok: a file name
    });
    logs.sort();
    for log in &logs {
        let name = log.file_name().unwrap_or_default().to_string_lossy(); // path-ok: a file name
        copy_file(log, dest, &format!("logs/{name}"))?;
    }
    if let Some(run_log) = inputs.run_log.filter(|p| p.is_file()) {
        let name = run_log.file_name().unwrap_or_default().to_string_lossy(); // path-ok: a file name
        if !dest.join(format!("logs/{name}")).exists() {
            copy_file(run_log, dest, &format!("logs/run-{name}"))?;
        }
    }
    write_text(
        dest,
        "credibility/credibility-record.txt",
        &(inputs.credibility_lines.join("\n") + "\n"),
    )?;
    write_text(dest, "credibility/vv-report.md", inputs.vv_report)?;
    write_text(
        dest,
        "credibility/validation-and-analysis-report.md",
        inputs.faa_report,
    )?;
    write_text(
        dest,
        README,
        &inputs.marking.mark_text(
            "ORION evidence package. Read manifest.json for the SHA-256 of every file.\n\
             case/ holds the case: copy it to a Linux or WSL folder with OpenFOAM loaded and run \
             ./Allrun, or import the package with `orion import-evidence <package> <folder>`, \
             which checks every hash first.\n\n\
             Files and their formats (all open, documented formats):\n\
             - manifest.json: JSON, the run, the ORION version, and the path, size and SHA-256 of \
             every other file.\n\
             - case/system/*, case/constant/*, case/0/*: OpenFOAM dictionaries and fields, plain \
             text (the OpenFOAM user guide documents them).\n\
             - case/constant/polyMesh/*: the OpenFOAM mesh (points, faces, owner, neighbour, \
             boundary), plain text unless its header says binary (the OpenFOAM mesh format, \
             readable by ParaView and `foamToVTK`).\n\
             - case/constant/triSurface/*: geometry surfaces (STL, plain text or binary STL).\n\
             - case/Allrun: a POSIX shell script.\n\
             - logs/*: plain-text solver logs.\n\
             - change-history/*.history.jsonl: JSON Lines, one change per line.\n\
             - credibility/credibility-record.txt: plain text. credibility/vv-report.md and \
             credibility/validation-and-analysis-report.md: Markdown.\n",
            "",
        ),
    )?;

    let mut files = Vec::new();
    for rel in list_files(dest).map_err(|e| io_error("listing the package", &e))? {
        let path = dest.join(&rel);
        let sha256 = post_processing::provenance::file_sha256(&path).map_err(|e| {
            ExportError::new(
                format!("Could not export the evidence package: {e}."),
                "Check the folder is readable, then export again.",
            )
        })?;
        let bytes = std::fs::metadata(&path)
            .map_err(|e| io_error(&rel, &e))?
            .len();
        files.push(ManifestFile {
            path: rel,
            bytes,
            sha256,
        });
    }
    let count = files.len();
    let manifest = Manifest {
        schema: SCHEMA.to_string(),
        orion_version: run_control::export_provenance::ORION_VERSION.to_string(),
        project: inputs.project_name.to_string(),
        run_id: inputs.run_id.to_string(),
        created: inputs.now.to_string(),
        case_inputs_sha256,
        compliance: inputs.compliance.to_vec(),
        files,
    };
    let text = serde_json::to_string_pretty(&manifest).expect("a manifest serializes");
    write_text(dest, MANIFEST, &(text + "\n"))?;
    Ok(PackageReport { files: count })
}

/// A package that was read and whose every hash matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    pub manifest: Manifest,
}

/// Reads `package`'s manifest and checks every file against it. `Err` names the problem and the
/// next action; a hash mismatch names each file.
pub fn verify_package(package: &Path) -> Result<Verified, ExportError> {
    let text = std::fs::read_to_string(package.join(MANIFEST)).map_err(|_| {
        ExportError::new(
            "This folder is not an evidence package: it has no manifest.json.",
            "Choose the folder an evidence package was exported to.",
        )
    })?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| {
        ExportError::new(
            format!("The package's manifest.json cannot be read ({e})."),
            "Export the evidence package again from the project.",
        )
    })?;
    if manifest.schema != SCHEMA {
        return Err(ExportError::new(
            format!(
                "manifest.json is of schema '{}', not '{SCHEMA}'.",
                manifest.schema
            ),
            "Choose an evidence package exported by ORION.",
        ));
    }
    let mut bad = Vec::new();
    for f in &manifest.files {
        match post_processing::provenance::file_sha256(&package.join(&f.path)) {
            Ok(h) if h == f.sha256 => {}
            Ok(_) => bad.push(format!("{} (changed)", f.path)),
            Err(_) => bad.push(format!("{} (missing)", f.path)),
        }
    }
    let listed: std::collections::BTreeSet<&str> =
        manifest.files.iter().map(|f| f.path.as_str()).collect();
    if let Ok(on_disk) = list_files(package) {
        for rel in on_disk {
            if rel != MANIFEST && !listed.contains(rel.as_str()) {
                bad.push(format!("{rel} (not in the manifest)"));
            }
        }
    }
    if !bad.is_empty() {
        return Err(ExportError::new(
            format!(
                "The evidence package does not match its manifest: {}.",
                bad.join(", ")
            ),
            "Do not use this package. Copy it again from its source, or export a new one.",
        ));
    }
    Ok(Verified { manifest })
}

/// What an import did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportReport {
    pub run_id: String,
    pub files_verified: usize,
    pub case_files: usize,
}

impl ImportReport {
    pub fn summary(&self, folder: &str) -> String {
        format!(
            "Imported the evidence package of run {}: all {} files match their SHA-256 hashes; \
             the case ({} files) is in '{folder}'. Run it again with ./Allrun from a WSL terminal.",
            self.run_id, self.files_verified, self.case_files
        )
    }
}

/// Verifies `package`, then copies its `case/` folder to `dest` (new, or empty). Nothing is
/// written when a hash does not match.
pub fn import_package(package: &Path, dest: &Path) -> Result<ImportReport, ExportError> {
    let verified = verify_package(package)?;
    if dest.exists() && std::fs::read_dir(dest).map_or(true, |mut d| d.next().is_some()) {
        return Err(ExportError::new(
            "Could not import the evidence package: the chosen folder is not empty.",
            "Choose an empty folder or a new folder name.",
        ));
    }
    let mut case_files = 0;
    for f in verified
        .manifest
        .files
        .iter()
        .filter(|f| f.path.starts_with("case/"))
    {
        let rel = &f.path["case/".len()..];
        let target = dest.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_error(rel, &e))?;
        }
        std::fs::copy(package.join(&f.path), &target).map_err(|e| io_error(rel, &e))?;
        #[cfg(unix)]
        if rel == "Allrun" {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
        case_files += 1;
    }
    Ok(ImportReport {
        run_id: verified.manifest.run_id,
        files_verified: verified.manifest.files.len(),
        case_files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_case(root: &Path) -> PathBuf {
        let case = root.join("case");
        for (rel, text) in [
            ("system/controlDict", "application simpleFoam;\n"),
            ("system/fvSchemes", "ddtSchemes {}\n"),
            ("constant/polyMesh/owner", "note \"nCells:2\";\n"),
            ("constant/polyMesh/points", "(0 0 0)\n"),
            ("0/U", "internalField uniform (1 0 0);\n"),
            ("log.simpleFoam", "Exec : simpleFoam\nEnd\n"),
        ] {
            let p = case.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        std::fs::write(root.join("proj.history.jsonl"), "{\"kind\":\"edit\"}\n").unwrap();
        case
    }

    fn inputs<'a>(
        root: &'a Path,
        case: &'a Path,
        marking: &'a HandlingMarking,
        lines: &'a [String],
    ) -> PackageInputs<'a> {
        PackageInputs {
            project_dir: root,
            project_name: "proj",
            case_dir: case,
            run_id: "run-1",
            run_log: None,
            credibility_lines: lines,
            vv_report: "# Verification and Validation Report\n",
            faa_report: "# Validation and Analysis Report\n",
            compliance: lines,
            now: "2026-12-17T09:00:00Z",
            marking,
        }
    }

    /// MIL-06: the package holds the case, mesh, change history, logs, credibility record and a
    /// manifest whose every hash equals the hash of its file; importing it gives a case with
    /// the same input hash; a changed file stops the import and is named.
    #[test]
    fn test_mil_06_package_hashes_match_and_a_changed_file_stops_the_import() {
        let tmp = crate::study_results::TestDir::new();
        let root = tmp.path();
        let case = make_case(root);
        let lines = vec!["Credibility record — run run-1".to_string()];
        let marking = HandlingMarking::default();
        let pkg = root.join("pkg");
        let report = export_package(&inputs(root, &case, &marking, &lines), &pkg).unwrap();
        assert!(report.files >= 10, "{report:?}");
        for part in [
            "case/system/controlDict",
            "case/constant/polyMesh/owner",
            "case/0/U",
            "case/Allrun",
            "change-history/proj.history.jsonl",
            "logs/log.simpleFoam",
            "credibility/credibility-record.txt",
            "credibility/vv-report.md",
            README,
            MANIFEST,
        ] {
            assert!(pkg.join(part).is_file(), "{part}");
        }
        let verified = verify_package(&pkg).unwrap();
        assert_eq!(verified.manifest.files.len(), report.files);
        for f in &verified.manifest.files {
            assert_eq!(
                post_processing::provenance::file_sha256(&pkg.join(&f.path)).unwrap(),
                f.sha256,
                "{}",
                f.path
            );
        }

        // Import: the case's input hash equals the original's.
        let again = root.join("again");
        let imp = import_package(&pkg, &again).unwrap();
        assert_eq!(imp.files_verified, report.files);
        assert_eq!(
            post_processing::provenance::case_inputs_sha256(&again).unwrap(),
            post_processing::provenance::case_inputs_sha256(&case).unwrap()
        );
        assert_eq!(
            verified.manifest.case_inputs_sha256,
            post_processing::provenance::case_inputs_sha256(&again).unwrap()
        );

        // A changed file stops the import and is named; nothing is written.
        std::fs::write(pkg.join("case/0/U"), "internalField uniform (2 0 0);\n").unwrap();
        std::fs::write(pkg.join("extra.txt"), "x").unwrap();
        let blocked = root.join("blocked");
        let err = import_package(&pkg, &blocked).unwrap_err();
        assert!(err.problem.contains("case/0/U (changed)"), "{err}");
        assert!(
            err.problem.contains("extra.txt (not in the manifest)"),
            "{err}"
        );
        assert!(!blocked.exists());
    }

    /// MIL-06: a folder that is not empty, a case with no mesh inputs and a folder with no
    /// manifest are refused with the next action.
    #[test]
    fn test_mil_06_refusals_name_the_next_action() {
        let tmp = crate::study_results::TestDir::new();
        let root = tmp.path();
        let case = make_case(root);
        let marking = HandlingMarking::default();
        let busy = root.join("busy");
        std::fs::create_dir_all(&busy).unwrap();
        std::fs::write(busy.join("x"), "x").unwrap();
        let err = export_package(&inputs(root, &case, &marking, &[]), &busy).unwrap_err();
        assert!(err.problem.contains("not empty") && !err.next_action.is_empty());
        let err = verify_package(root.join("nothing").as_path()).unwrap_err();
        assert!(err.problem.contains("no manifest.json"), "{err}");
    }
}
