//! Project-file creation. TOR-01-SSU1p1F.
//!
//! The file is written crash-atomically (`project_store::atomic_write`, TOR-08-4IgNFBl); every
//! later save of the full `ProjectState` goes through the same write path.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Units {
    Millimeters,
    /// GEO-04.
    Centimeters,
    Meters,
    Inches,
    /// GEO-04.
    Feet,
}

impl Units {
    pub const ALL: [Units; 5] = [
        Units::Millimeters,
        Units::Centimeters,
        Units::Meters,
        Units::Inches,
        Units::Feet,
    ];

    /// Converts a length entered in these units to meters. Issue #38 review: the single source
    /// of truth is `meshing::case_writer::LengthUnit::to_metres` — the conversion the meshing
    /// case is written with — so the reference length (seeded from the chord) and the written
    /// geometry can never differ, not even by one ulp.
    pub fn to_meters(self, value: f64) -> f64 {
        meshing::case_writer::LengthUnit::from(self).to_metres(value)
    }
}

/// Issue #38: the meshing case writer's name for the project unit, so the case it writes
/// converts every length to metres.
impl From<Units> for meshing::case_writer::LengthUnit {
    fn from(units: Units) -> Self {
        match units {
            Units::Millimeters => Self::Millimetre,
            Units::Centimeters => Self::Centimetre,
            Units::Meters => Self::Metre,
            Units::Inches => Self::Inch,
            Units::Feet => Self::Foot,
        }
    }
}

impl From<meshing::case_writer::LengthUnit> for Units {
    fn from(unit: meshing::case_writer::LengthUnit) -> Self {
        use meshing::case_writer::LengthUnit;
        match unit {
            LengthUnit::Millimetre => Self::Millimeters,
            LengthUnit::Centimetre => Self::Centimeters,
            LengthUnit::Metre => Self::Meters,
            LengthUnit::Inch => Self::Inches,
            LengthUnit::Foot => Self::Feet,
        }
    }
}

const FORBIDDEN_NAME_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Why `name` cannot be used as a project file name (naming the fix), or `None` if it can.
/// The name becomes a file name, so path separators and reserved characters are rejected
/// rather than allowed to steer the write outside the chosen folder.
pub fn name_problem(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some(ui_text::tr!("project.enter_a_project_name").to_string());
    }
    if trimmed
        .chars()
        .any(|c| FORBIDDEN_NAME_CHARS.contains(&c) || c.is_control())
        || trimmed.ends_with('.')
    {
        return Some(ui_text::tr!("project.project_names_cannot_contain_or_end").to_string());
    }
    None
}

impl std::fmt::Display for Units {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Units::Millimeters => "mm",
            Units::Centimeters => "cm",
            Units::Meters => "m",
            Units::Inches => "in",
            Units::Feet => "ft",
        };
        write!(f, "{s}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub name: String,
    pub units: Units,
}

/// Writes `<dir>/<name>.orion.json` and returns its path. Never replaces an existing
/// project file (issue #138): a name already used in `dir` — compared as the file system does,
/// so `alpha` and `Alpha` collide on Windows — is an `AlreadyExists` error, and the existing
/// file is left exactly as it is.
pub fn create(dir: &Path, name: &str, units: Units) -> std::io::Result<PathBuf> {
    if let Some(problem) = name_problem(name) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            problem,
        ));
    }
    let name = name.trim();
    let project = Project {
        name: name.to_string(),
        units,
    };
    let path = dir.join(format!("{name}.orion.json"));
    let already_exists = || {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            ui_text::tr!("project.a_project_named_already_exists_in", name = name),
        )
    };
    if path.exists() {
        return Err(already_exists());
    }
    // Issue #149: a project of this name that was deleted can leave its lock, recovery data,
    // histories and analysis files behind. They are keyed on the name alone, so a new project
    // would pick them up (a stale lock, a recovery prompt, someone else's change history).
    let leftovers = leftover_file_names(dir, name);
    if !leftovers.is_empty() {
        return Err(std::io::Error::other(ui_text::tr!(
            "project.files_left_by_an_earlier_project",
            name = name,
            leftovers = leftovers.join(", ")
        )));
    }
    // ARC-08 / VER-18 / REL-10: the file is a full project file from the start, in the same
    // envelope every later save writes (format version and checksum), so a project that is
    // never saved again (a crash, a script) still opens as the current format.
    let state = crate::project_state::ProjectState {
        project: Some(project),
        ..Default::default()
    };
    let saved_at_unix_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let json = project_store::autosave::stamped_bytes(&state, saved_at_unix_ns)?;
    // Issue #149: the name is reserved and written in one step. `create_new` fails if the file
    // appeared since the check above, so a project made in between is never replaced (a
    // temp-file rename silently replaced it). The file is small; a crash mid-write leaves a
    // truncated file that the next Create refuses as an existing name.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                already_exists()
            } else {
                e
            }
        })?;
    use std::io::Write;
    if let Err(e) = file.write_all(&json).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

/// PRJ-01 / ARC-07: the OpenFOAM case folder of project `name` in `dir` —
/// `<dir>/<name>.case`, a plain case folder next to the project file, so each project keeps its
/// own mesh, setup and results and a zip of the project folder holds the case.
pub fn case_dir(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}.case", name.trim()))
}

/// The case folder used before any project is open: in the temp folder, but one per process,
/// so two ORION windows never write into the same case.
pub fn unsaved_case_dir() -> PathBuf {
    std::env::temp_dir().join(format!("orion-case-{}", std::process::id()))
}

/// Issue #149: the files keyed on project `name` that already sit in `dir` — what an earlier
/// project of that name left behind (its lock, recovery data, change history, run history,
/// convergence studies, credibility record).
pub fn leftover_files(dir: &Path, name: &str) -> Vec<PathBuf> {
    if name_problem(name).is_some() {
        return Vec::new();
    }
    let name = name.trim();
    // A project that exists owns its files: they are not leftovers.
    if project_store::project_file::project_exists(dir, name) {
        return Vec::new();
    }
    let project_file = dir.join(format!("{name}.orion.json"));
    std::iter::once(project_store::lock::lock_path(&project_file))
        .chain(project_store::autosave::all_segment_paths(dir, name))
        .chain(record_files(dir, name))
        .chain(record_folders(dir, name))
        .filter(|path| path.exists())
        .collect()
}

/// The folders beside a project file that are keyed on its name: the snapshot store (change
/// history and run inputs, PHY-36/PHY-39) and the kept earlier versions (REL-07). A deleted
/// project's folders are leftovers just like its files (issue #149), and a new project of the
/// same name must not inherit another project's versions or snapshots. The study cases folder
/// (PHY-29) is one too; Save As does not copy it (results, often large).
pub fn record_folders(dir: &Path, name: &str) -> [PathBuf; 3] {
    let name = name.trim();
    [
        project_store::snapshots::store_root(dir, name),
        project_store::versions::versions_dir(dir, name),
        crate::study_run::study_dir(dir, name),
    ]
}

/// BAS-01 (Save As): the files beside a project file that hold its records — change history,
/// the marker of edits its history is missing, run history, convergence studies, credibility
/// record — whether or not they exist yet. Not the lock or the recovery copies, which belong to
/// one open session of the project and are never carried to another.
pub fn record_files(dir: &Path, name: &str) -> [PathBuf; 7] {
    let name = name.trim();
    [
        change_history::history_path(dir, name),
        change_history::behind_marker_path(dir, name),
        run_control::history::history_file_for_project(dir, name),
        numerical_trust::study::StudyStore::path(dir, name),
        numerical_trust::credibility::CredibilityStore::path(dir, name),
        // MIL-07: a copy of a marked project stays marked.
        project_store::marking::HandlingMarking::path(dir, name),
        // PRJ-10: its notes and tags.
        project_store::annotations::Annotations::path(dir, name),
    ]
}

/// `leftover_files`, by file name only — never the folder, which a message must not show.
pub fn leftover_file_names(dir: &Path, name: &str) -> Vec<String> {
    leftover_files(dir, name)
        .iter()
        .filter_map(|path| path.file_name())
        .map(|file| file.to_string_lossy().into_owned())
        .collect()
}

/// Issue #149 review: removes the files an earlier project of this name left behind, so the name
/// can be used again. Returns how many were removed. A lock file a live process holds (the
/// project is open in a window) is not removed, and neither is anything that cannot be: the
/// error names every file left and why (by name, never by path), and the rest are still removed.
pub fn clear_leftovers(dir: &Path, name: &str) -> Result<usize, String> {
    // Never for a name that is not a plain project name (`..\x` would reach out of the folder),
    // and never for a project that exists: its history, runs and recovery data are its own.
    if let Some(problem) = name_problem(name) {
        return Err(ui_text::tr!(
            "project.is_not_a_usable_project_name",
            value = name.trim(),
            problem = problem
        ));
    }
    let name = name.trim();
    if project_store::project_file::project_exists(dir, name) {
        return Err(ui_text::tr!(
            "project.a_project_named_exists_in_this",
            name = name
        ));
    }
    // A project open in any window — this one or another — holds its lock: its files are in use.
    match project_store::lock::is_held(&dir.join(format!("{name}.orion.json"))) {
        Ok(false) => {}
        Ok(true) => {
            return Err(ui_text::tr!(
                "project.is_open_in_a_orion_window",
                name = name
            ))
        }
        Err(e) => {
            return Err(ui_text::tr!(
                "project.it_could_not_be_checked_whether",
                name = name,
                e = e
            ))
        }
    }
    let mut removed = 0;
    let mut left: Vec<String> = Vec::new();
    for path in leftover_files(dir, name) {
        let file = path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match result {
            Ok(()) => removed += 1,
            Err(e) => left.push(format!("{file} ({e})")),
        }
    }
    if left.is_empty() {
        Ok(removed)
    } else {
        Err(ui_text::tr!(
            "project.could_not_remove",
            left = left.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #149 / REL-07: a deleted project's snapshot store and earlier-versions folder are
    /// leftovers like its files: a new project of that name is refused until they are cleared,
    /// and clearing removes the folders with everything in them.
    #[test]
    fn test_issue_149_leftover_folders_are_found_and_cleared() {
        let dir = std::env::temp_dir().join(format!("orion-test-149f-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "Gone Study";
        let versions = project_store::versions::versions_dir(&dir, name);
        std::fs::create_dir_all(&versions).unwrap();
        std::fs::write(versions.join("save-00000000000000000001.json"), "{}").unwrap();
        let names = leftover_file_names(&dir, name);
        assert_eq!(names, vec![format!("{name}.versions")]);
        project_store::snapshots::SnapshotStore::open(&dir, name)
            .unwrap()
            .put_object(b"x")
            .unwrap();
        assert_eq!(leftover_files(&dir, name).len(), 2);
        let err = create(&dir, name, Units::Meters).unwrap_err();
        assert!(err.to_string().contains(".snapshots"), "{err}");
        assert!(err.to_string().contains(".versions"), "{err}");
        assert_eq!(clear_leftovers(&dir, name), Ok(2));
        assert!(!versions.exists());
        assert!(!project_store::snapshots::store_root(&dir, name).exists());
        create(&dir, name, Units::Meters).unwrap();
        // An existing project owns its folders: they are never leftovers.
        std::fs::create_dir_all(&versions).unwrap();
        assert!(leftover_files(&dir, name).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ARC-08 / VER-18 / REL-10: a project file is in the current format from the moment it is
    /// created, before any save: it carries the current format version and a checksum that
    /// matches, it needs no migration (no backup is made on open), and it reads back as a valid
    /// project state.
    #[test]
    fn test_arc_08_a_new_project_file_has_the_format_version_and_checksum() {
        let dir = std::env::temp_dir().join(format!("orion-test-arc08-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = create(&dir, "Fresh", Units::Inches).unwrap();

        let doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let current = project_store::format_backup::CURRENT_FORMAT_VERSION;
        assert_eq!(
            doc["format_version"],
            serde_json::Value::from(current),
            "{doc}"
        );
        let checksum = doc[project_store::autosave::CHECKSUM_KEY]
            .as_str()
            .expect("a checksum");
        assert_eq!(checksum.len(), 64);
        assert_eq!(
            project_store::format_backup::file_format_version(&path).unwrap(),
            current
        );
        assert_eq!(
            project_store::format_backup::backup_before_migration(&dir, "Fresh").unwrap(),
            None,
            "a new file needs no migration"
        );
        let (state, saved_at) =
            project_store::autosave::load_stamped::<crate::project_state::ProjectState>(&path)
                .expect("the new file reads back with its checksum checked");
        assert!(saved_at > 0);
        state.validate().expect("a valid project state");
        assert_eq!(
            state.project,
            Some(Project {
                name: "Fresh".into(),
                units: Units::Inches
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TOR-01-SSU1p1F: creating a project writes a file with the chosen name, whose contents
    /// round-trip the name and unit system.
    #[test]
    fn test_create_writes_project_file_with_name_and_units() {
        let dir = std::env::temp_dir().join(format!("orion-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let path = create(&dir, "External Aero Study", Units::Millimeters).unwrap();
        assert!(path.exists());
        assert_eq!(path.file_name().unwrap(), "External Aero Study.orion.json");

        let (state, _) =
            project_store::autosave::load_stamped::<crate::project_state::ProjectState>(&path)
                .unwrap();
        let project = state.project.expect("the project");
        assert_eq!(project.name, "External Aero Study");
        assert_eq!(project.units, Units::Millimeters);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #138: creating a project whose name is already a project file in the folder is an
    /// `AlreadyExists` error that leaves the existing file byte-for-byte as it was — including
    /// a name that differs only in case, which is the same file on Windows.
    #[test]
    fn test_issue_138_create_never_overwrites_an_existing_project() {
        let dir = std::env::temp_dir().join(format!("orion-test-138-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = create(&dir, "Keep Me", Units::Meters).unwrap();
        // The saved project grows past the bare name/units file, as a real one does.
        std::fs::write(&path, "{\"saved\": \"edits that must survive\"}").unwrap();
        let before = std::fs::read(&path).unwrap();

        for (name, units) in [
            ("Keep Me", Units::Meters),
            ("  Keep Me  ", Units::Millimeters),
        ] {
            let err = create(&dir, name, units).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists, "{name:?}");
            assert!(
                err.to_string().contains("'Keep Me' already exists"),
                "{err}"
            );
            assert_eq!(std::fs::read(&path).unwrap(), before, "{name:?}");
        }
        #[cfg(windows)]
        {
            let err = create(&dir, "keep me", Units::Meters).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
            assert_eq!(std::fs::read(&path).unwrap(), before);
        }
        // A different name is still created.
        assert!(create(&dir, "Keep Me Too", Units::Meters).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #149: creating is exclusive. Sixteen threads create the same project at the same
    /// moment: exactly one wins, the others get `AlreadyExists`, and the file holds the winner's
    /// own content — never a blend, never a later thread's replacement (an exists-check followed
    /// by a temp-file rename let several of them "succeed", the last one replacing the rest).
    #[test]
    fn test_issue_149_create_is_exclusive_under_a_race() {
        let dir = std::env::temp_dir().join(format!("orion-test-149-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for round in 0..20 {
            let name = format!("Race {round}");
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
            let handles: Vec<_> = (0..16)
                .map(|i| {
                    let (dir, name, barrier) = (dir.clone(), name.clone(), barrier.clone());
                    let units = [Units::Millimeters, Units::Meters, Units::Inches][i % 3];
                    std::thread::spawn(move || {
                        barrier.wait();
                        (units, create(&dir, &name, units))
                    })
                })
                .collect();
            let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
            let winners: Vec<_> = results.iter().filter(|(_, r)| r.is_ok()).collect();
            assert_eq!(winners.len(), 1, "round {round}: exactly one create wins");
            for (_, result) in results.iter().filter(|(_, r)| r.is_err()) {
                assert_eq!(
                    result.as_ref().unwrap_err().kind(),
                    std::io::ErrorKind::AlreadyExists,
                    "round {round}"
                );
            }
            let (stored, _) = project_store::autosave::load_stamped::<
                crate::project_state::ProjectState,
            >(&dir.join(format!("{name}.orion.json")))
            .unwrap();
            assert_eq!(
                stored.project.expect("the project").units,
                winners[0].0,
                "round {round}: the winner's content"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Issue #149: files an earlier project of the same name left behind — its lock, recovery
    /// data, change history, run history, studies or credibility record — are keyed on the name
    /// alone, so a new project would inherit them. Creating is refused, naming each kind (never
    /// a path), nothing is created, and once they are gone it works.
    #[test]
    fn test_issue_149_create_refuses_a_name_with_leftover_files() {
        use project_store::autosave::{segment_path, Generation};
        let dir = std::env::temp_dir().join(format!("orion-test-149-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "Left Behind";
        let project_file = dir.join(format!("{name}.orion.json"));
        let leftovers = [
            (project_store::lock::lock_path(&project_file), "lock file"),
            (segment_path(&dir, name, Generation::B), "recovery data"),
            (
                project_store::autosave::legacy_segment_path(&dir, name, Generation::A),
                "recovery data",
            ),
            (change_history::history_path(&dir, name), "change history"),
            (
                run_control::history::history_file_for_project(&dir, name),
                "run history",
            ),
            (
                numerical_trust::study::StudyStore::path(&dir, name),
                "convergence studies",
            ),
            (
                numerical_trust::credibility::CredibilityStore::path(&dir, name),
                "credibility record",
            ),
        ];
        for (path, kind) in &leftovers {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
            let err = create(&dir, name, Units::Meters).unwrap_err();
            let text = err.to_string();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(
                text.contains("files left by an earlier project named 'Left Behind'")
                    && text.contains(&file),
                "{kind}: {text}"
            );
            assert!(!text.contains(&*dir.to_string_lossy()), "no path: {text}");
            assert!(!project_file.exists(), "{kind}: nothing was created");
            std::fs::remove_file(path).unwrap();
        }
        // All of them at once are all named.
        for (path, _) in &leftovers {
            std::fs::write(path, "x").unwrap();
        }
        let text = create(&dir, name, Units::Meters).unwrap_err().to_string();
        for (path, kind) in &leftovers {
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(text.contains(&file), "{kind}: {text}");
        }
        assert_eq!(leftover_files(&dir, name).len(), leftovers.len());
        // A project open in a window — its project file gone, its lock held — is not cleared at
        // all: its files are in use, so not one of them is removed.
        std::fs::remove_file(project_store::lock::lock_path(&project_file)).unwrap();
        let held = project_store::lock::acquire_lock(&project_file).unwrap();
        let before = leftover_files(&dir, name).len();
        assert!(before >= leftovers.len(), "{before}");
        let problem = clear_leftovers(&dir, name).unwrap_err();
        assert!(
            problem.contains("is open in a ORION window")
                && !problem.contains(&*dir.to_string_lossy()),
            "{problem}"
        );
        assert_eq!(leftover_files(&dir, name).len(), before, "nothing removed");
        held.release();
        assert!(clear_leftovers(&dir, name).unwrap() > 0);
        assert!(leftover_files(&dir, name).is_empty());
        assert_eq!(clear_leftovers(&dir, name), Ok(0), "nothing left to clear");
        for (path, _) in &leftovers {
            std::fs::write(path, "x").unwrap();
        }
        assert_eq!(clear_leftovers(&dir, name), Ok(leftovers.len()));
        assert!(create(&dir, name, Units::Meters).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_create_rejects_path_traversal_names() {
        let dir = std::env::temp_dir().join(format!("orion-test-trav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for bad in ["..\\escape", "../escape", "a:b", ".."] {
            assert!(
                create(&dir, bad, Units::Meters).is_err(),
                "{bad} must be rejected"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_units_to_meters() {
        assert!((Units::Millimeters.to_meters(10.0) - 0.010).abs() < 1e-12);
        assert!((Units::Inches.to_meters(1.0) - 0.0254).abs() < 1e-12);
        assert_eq!(Units::Meters.to_meters(3.0), 3.0);
    }

    /// Issue #38 review: the project's conversion and the meshing case writer's are one table —
    /// bit-for-bit equal for every unit, including values where `* 1e-3` and `/ 1000` differ.
    #[test]
    fn test_issue_38_units_and_length_unit_agree_exactly() {
        use meshing::case_writer::LengthUnit;
        // 0.9 * 1e-3 != 0.9 / 1000 in f64: exactly the value a second table would get wrong.
        assert_ne!(0.9_f64 * 1e-3, 0.9_f64 / 1000.0);
        for units in Units::ALL {
            let unit = LengthUnit::from(units);
            for v in [0.9, 1.3, 1.8, 1.0, 7.0, 100.0, 1234.567, -2000.0, 39.37] {
                assert_eq!(
                    units.to_meters(v).to_bits(),
                    unit.to_metres(v).to_bits(),
                    "{units:?} {v}"
                );
            }
        }
        assert_eq!(Units::Millimeters.to_meters(0.9), 0.9 / 1000.0);
    }

    /// PRJ-01: two projects never share a case folder, and each case sits in its project folder.
    #[test]
    fn each_project_has_its_own_case_folder_inside_its_folder() {
        let dir = Path::new("projects");
        let wing = case_dir(dir, "wing");
        let duct = case_dir(dir, " duct ");
        assert_ne!(wing, duct);
        assert_eq!(wing, dir.join("wing.case"));
        assert_eq!(duct, dir.join("duct.case"));
        assert!(unsaved_case_dir().ends_with(format!("orion-case-{}", std::process::id())));
    }
}
