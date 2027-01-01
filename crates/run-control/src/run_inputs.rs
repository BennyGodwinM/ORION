//! PHY-39: every run is linked to the exact inputs that made it, so its results can be traced
//! to them and the input case made again.
//!
//! When a run starts, every input file of the case (`0/`, `constant/` with the mesh, `system/`:
//! the same set as `post_processing::provenance::case_inputs_sha256`) is stored in the
//! project's snapshot store (`project_store::snapshots`, content-addressed, so a mesh shared by
//! many runs is stored once), with a manifest listing each file's path and hash. The run's
//! record keeps the manifest's hash, the inputs' SHA-256 (the one exports carry, MIL-03), and
//! the change-history entry the project was at. `rebuild` writes the case again from the
//! store, and checks the rebuilt inputs hash to the recorded value.

use post_processing::provenance::{case_inputs_sha256, INPUT_FOLDERS};
use project_store::snapshots::SnapshotStore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The manifest's schema name and version.
const SCHEMA: &str = "orion-run-inputs";
const VERSION: u32 = 1;

/// What a run record keeps about the run's inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunInputs {
    /// The snapshot-store object holding the manifest.
    pub manifest: String,
    /// `case_inputs_sha256` of the inputs when the run started.
    pub inputs_sha256: String,
    /// How many input files the manifest lists.
    pub files: usize,
    /// The change-history entry the project was at when the run started (`None` with no
    /// recorded change yet).
    #[serde(default)]
    pub history_entry: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    schema: String,
    version: u32,
    /// (case-relative path with `/` separators, object hash), in path order.
    files: Vec<(String, String)>,
}

fn input_files(case_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| ui_text::tr!("run_control.run_inputs.could_not_list", rel = rel, e = e))?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                ui_text::tr!("run_control.run_inputs.could_not_list", rel = rel, e = e)
            })?;
            let name = entry.file_name().to_string_lossy().into_owned(); // path-ok: a name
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
    let mut files = Vec::new();
    for folder in INPUT_FOLDERS {
        let dir = case_dir.join(folder);
        if dir.is_dir() {
            walk(&dir, folder, &mut files)?;
        }
    }
    if files.is_empty() {
        return Err(ui_text::tr!("run_control.run_inputs.the_case_has_no_input_files").into());
    }
    files.sort();
    Ok(files)
}

/// Stores the inputs of `case_dir` in `store` and returns what the run record keeps.
/// `history_entry` is the change-history entry the project is at.
pub fn capture(
    store: &SnapshotStore,
    case_dir: &Path,
    history_entry: Option<u64>,
) -> Result<RunInputs, String> {
    let files = input_files(case_dir)?;
    let mut listed = Vec::with_capacity(files.len());
    for (rel, path) in &files {
        let bytes = std::fs::read(path)
            .map_err(|e| ui_text::tr!("run_control.run_inputs.could_not_read", rel = rel, e = e))?;
        let hash = store.put_object(&bytes).map_err(|e| {
            ui_text::tr!("run_control.run_inputs.could_not_store", rel = rel, e = e)
        })?;
        listed.push((rel.clone(), hash));
    }
    let manifest = Manifest {
        schema: SCHEMA.into(),
        version: VERSION,
        files: listed,
    };
    let text = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let manifest_hash = store.put_object(&text).map_err(|e| {
        ui_text::tr!(
            "run_control.run_inputs.could_not_store_the_input_list",
            e = e
        )
    })?;
    Ok(RunInputs {
        manifest: manifest_hash,
        inputs_sha256: case_inputs_sha256(case_dir)?,
        files: manifest.files.len(),
        history_entry,
    })
}

fn read_manifest(store: &SnapshotStore, hash: &str) -> Result<Manifest, String> {
    let bytes = store
        .get_object(hash)
        .map_err(|e| ui_text::tr!("run_control.run_inputs.the_run_s_input_list_could", e = e))?;
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|e| ui_text::tr!("run_control.run_inputs.the_run_s_input_list_is", e = e))?;
    if manifest.schema != SCHEMA || manifest.version > VERSION {
        return Err(ui_text::tr!(
            "run_control.run_inputs.the_run_s_input_list_is_2",
            schema = manifest.schema,
            version = manifest.version
        ));
    }
    Ok(manifest)
}

/// Writes the inputs of a run into `dest` (created; it must be empty or not exist yet) and
/// checks the rebuilt inputs give the SHA-256 recorded for the run. Returns how many files were
/// written.
pub fn rebuild(store: &SnapshotStore, inputs: &RunInputs, dest: &Path) -> Result<usize, String> {
    if dest.exists()
        && std::fs::read_dir(dest)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(ui_text::tr!("run_control.run_inputs.the_chosen_folder_is_not_empty").into());
    }
    let manifest = read_manifest(store, &inputs.manifest)?;
    for (rel, hash) in &manifest.files {
        // Only plain relative paths under the three input folders are written.
        let safe = INPUT_FOLDERS
            .iter()
            .any(|f| rel.starts_with(&format!("{f}/")))
            && !rel
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..");
        if !safe {
            return Err(ui_text::tr!(
                "run_control.run_inputs.the_run_s_input_list_names",
                rel = rel
            ));
        }
        let bytes = store.get_object(hash).map_err(|e| {
            ui_text::tr!(
                "run_control.run_inputs.could_not_be_read_from_the",
                rel = rel,
                e = e
            )
        })?;
        let path = dest.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ui_text::tr!(
                    "run_control.run_inputs.could_not_create_the_folder_for",
                    rel = rel,
                    e = e
                )
            })?;
        }
        std::fs::write(&path, bytes).map_err(|e| {
            ui_text::tr!("run_control.run_inputs.could_not_write", rel = rel, e = e)
        })?;
    }
    let rebuilt = case_inputs_sha256(dest)?;
    if rebuilt != inputs.inputs_sha256 {
        return Err(ui_text::tr!(
            "run_control.run_inputs.the_rebuilt_inputs_do_not_match",
            rebuilt = rebuilt,
            inputs_sha256 = inputs.inputs_sha256
        ));
    }
    Ok(manifest.files.len())
}

/// PHY-40: one input file two runs hold differently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDifference {
    /// Case-relative path with `/` separators.
    pub path: String,
    /// The store object the first run holds under the path (`None`: the run has no such file).
    pub left: Option<String>,
    /// The same for the second run.
    pub right: Option<String>,
}

/// The input files the two runs hold differently (added, removed or changed), in path order:
/// empty when the two runs started from identical inputs.
pub fn compare(
    store: &SnapshotStore,
    a: &RunInputs,
    b: &RunInputs,
) -> Result<Vec<FileDifference>, String> {
    use std::collections::BTreeMap;
    let left: BTreeMap<String, String> = read_manifest(store, &a.manifest)?
        .files
        .into_iter()
        .collect();
    let right: BTreeMap<String, String> = read_manifest(store, &b.manifest)?
        .files
        .into_iter()
        .collect();
    let mut paths: Vec<&String> = left.keys().chain(right.keys()).collect();
    paths.sort();
    paths.dedup();
    Ok(paths
        .into_iter()
        .filter(|p| left.get(*p) != right.get(*p))
        .map(|p| FileDifference {
            path: p.clone(),
            left: left.get(p).cloned(),
            right: right.get(p).cloned(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-run-inputs-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn case(dir: &Path) -> PathBuf {
        let case = dir.join("wing.case");
        write(
            &case.join("system/controlDict"),
            b"application simpleFoam;\n",
        );
        write(
            &case.join("system/fvSchemes"),
            b"ddtSchemes { default steadyState; }\n",
        );
        write(&case.join("constant/polyMesh/points"), &[0u8, 1, 2, 255, 7]);
        write(&case.join("0/U"), b"internalField uniform (40 0 0);\n");
        // Run products are not inputs.
        write(&case.join("100/U"), b"results\n");
        write(&case.join("processor0/constant/polyMesh/points"), b"p\n");
        write(&case.join("log.simpleFoam"), b"log\n");
        case
    }

    /// PHY-40: two runs' inputs are compared file by file; the files listed are exactly the
    /// ones a byte comparison of the two input folders finds different.
    #[test]
    fn test_phy_40_compare_lists_exactly_the_files_that_differ() {
        let dir = scratch("compare");
        let case = case(&dir);
        let store = SnapshotStore::open(&dir, "wing").unwrap();
        let first = capture(&store, &case, Some(1)).unwrap();
        let same = capture(&store, &case, Some(1)).unwrap();
        assert!(compare(&store, &first, &same).unwrap().is_empty());

        write(&case.join("0/U"), b"internalField uniform (60 0 0);\n");
        write(&case.join("system/fvModels"), b"new;\n");
        std::fs::remove_file(case.join("system/fvSchemes")).unwrap();
        let second = capture(&store, &case, Some(2)).unwrap();
        let listed: Vec<(String, bool, bool)> = compare(&store, &first, &second)
            .unwrap()
            .into_iter()
            .map(|d| (d.path, d.left.is_some(), d.right.is_some()))
            .collect();
        assert_eq!(
            listed,
            vec![
                ("0/U".to_string(), true, true),
                ("system/fvModels".to_string(), false, true),
                ("system/fvSchemes".to_string(), true, false),
            ]
        );

        // The byte-level check: rebuild both input folders and compare file by file.
        let (a, b) = (dir.join("a"), dir.join("b"));
        rebuild(&store, &first, &a).unwrap();
        rebuild(&store, &second, &b).unwrap();
        let mut by_bytes = Vec::new();
        for rel in [
            "0/U",
            "system/controlDict",
            "system/fvModels",
            "system/fvSchemes",
            "constant/polyMesh/points",
        ] {
            if std::fs::read(a.join(rel)).ok() != std::fs::read(b.join(rel)).ok() {
                by_bytes.push(rel.to_string());
            }
        }
        by_bytes.sort();
        let paths: Vec<String> = listed.into_iter().map(|d| d.0).collect();
        assert_eq!(paths, by_bytes);
    }

    /// PHY-39: for any run, the exact input case can be made again, giving identical files —
    /// even after the case was edited and run again since.
    #[test]
    fn test_phy_39_rebuild_gives_the_exact_inputs_of_each_run() {
        let dir = scratch("rebuild");
        let case = case(&dir);
        let store = SnapshotStore::open(&dir, "wing").unwrap();
        let first = capture(&store, &case, Some(3)).unwrap();
        assert_eq!(first.files, 4);
        assert_eq!(first.history_entry, Some(3));
        assert_eq!(first.inputs_sha256, case_inputs_sha256(&case).unwrap());

        // The case changes and a second run starts from it.
        write(&case.join("0/U"), b"internalField uniform (60 0 0);\n");
        let second = capture(&store, &case, Some(4)).unwrap();
        assert_ne!(first.manifest, second.manifest);

        let out = dir.join("rebuilt-first");
        assert_eq!(rebuild(&store, &first, &out).unwrap(), 4);
        for rel in [
            "system/controlDict",
            "system/fvSchemes",
            "constant/polyMesh/points",
        ] {
            assert_eq!(
                std::fs::read(out.join(rel)).unwrap(),
                std::fs::read(case.join(rel)).unwrap(),
                "{rel}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(out.join("0/U")).unwrap(),
            "internalField uniform (40 0 0);\n"
        );
        assert!(!out.join("100").exists() && !out.join("log.simpleFoam").exists());

        let out2 = dir.join("rebuilt-second");
        rebuild(&store, &second, &out2).unwrap();
        assert_eq!(
            case_inputs_sha256(&out2).unwrap(),
            case_inputs_sha256(&case).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file shared by two runs (the mesh) is stored once.
    #[test]
    fn test_phy_39_unchanged_files_are_stored_once() {
        let dir = scratch("dedup");
        let case = case(&dir);
        let store = SnapshotStore::open(&dir, "wing").unwrap();
        capture(&store, &case, None).unwrap();
        let objects = || {
            std::fs::read_dir(store.root().join("objects"))
                .unwrap()
                .count()
        };
        let before = objects();
        capture(&store, &case, None).unwrap();
        assert_eq!(objects(), before, "the same inputs add nothing");
        write(&case.join("0/U"), b"changed\n");
        capture(&store, &case, None).unwrap();
        // One changed file and one new manifest.
        assert_eq!(objects(), before + 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A damaged store is named, never rebuilt silently wrong; a used folder is refused.
    #[test]
    fn test_phy_39_damaged_object_or_used_folder_is_refused() {
        let dir = scratch("damaged");
        let case = case(&dir);
        let store = SnapshotStore::open(&dir, "wing").unwrap();
        let inputs = capture(&store, &case, None).unwrap();
        let used = dir.join("used");
        write(&used.join("mine.txt"), b"keep");
        assert_eq!(
            rebuild(&store, &inputs, &used).unwrap_err(),
            "the chosen folder is not empty"
        );
        let hash = post_processing_hash(b"application simpleFoam;\n");
        std::fs::write(store.root().join("objects").join(&hash), b"tampered").unwrap();
        let err = rebuild(&store, &inputs, &dir.join("out")).unwrap_err();
        assert!(
            err.contains("system/controlDict could not be read"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn post_processing_hash(bytes: &[u8]) -> String {
        project_store::snapshots::sha256_hex(bytes)
    }
}
