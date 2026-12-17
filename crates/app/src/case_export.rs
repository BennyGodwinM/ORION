//! PRJ-07: export a clean, portable copy of a case — one that runs from a plain WSL terminal
//! on another machine with `./Allrun`.
//!
//! The copy holds the case's inputs only: `system/`, `constant/` (mesh and surfaces included)
//! and the initial conditions `0/`. It leaves out what a run produced or what ties the case to
//! this machine: `processor*` folders, later time folders, `postProcessing/`, `log.*` files,
//! `dynamicCode/` and the app's own bookkeeping files. A text file that names this case's own
//! folder by an absolute path (Windows `C:\…` or WSL `/mnt/c/…`) gets `$FOAM_CASE` instead; any
//! other absolute path is listed in the report, file and line, so the user can fix it. An
//! `Allrun` script runs the solver the case's controlDict names (OpenFOAM 11's `foamRun` reads
//! its `solver` entry; v2406 runs the `application`), and `README.txt` says how to run it.

use project_store::marking::HandlingMarking;
use std::path::{Path, PathBuf};

/// What an export did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportReport {
    /// How many files were copied (Allrun and README.txt not counted).
    pub files_copied: usize,
    /// Case-relative names of what was left out (top-level entries only).
    pub left_out: Vec<String>,
    /// Absolute paths to this case's folder replaced by `$FOAM_CASE`: (file, line).
    pub paths_made_relative: Vec<(String, usize)>,
    /// Absolute paths outside the case still in the copy: (file, line). The copy may not run on
    /// another machine until they are fixed.
    pub absolute_paths_left: Vec<(String, usize)>,
    /// MIL-07: copied files that cannot carry the handling marking inside them (binary files and
    /// surface files, whose formats have no comment line); MARKING.txt beside them carries it.
    pub unmarked: Vec<String>,
}

impl ExportReport {
    /// The one-paragraph outcome shown on screen and printed by the CLI.
    pub fn summary(&self, folder_name: &str) -> String {
        let mut text = format!(
            "Exported {} files to '{folder_name}'. Run it from a WSL terminal with ./Allrun.",
            self.files_copied
        );
        if !self.absolute_paths_left.is_empty() {
            let places: Vec<String> = self
                .absolute_paths_left
                .iter()
                .map(|(f, l)| format!("{f} line {l}"))
                .collect();
            text.push_str(&format!(
                " These lines name a file outside the case by its full path and will not work on \
                 another machine: {}. Copy that file into the case and refer to it with \
                 $FOAM_CASE.",
                places.join(", ")
            ));
        }
        if !self.unmarked.is_empty() {
            text.push_str(&format!(
                " The handling marking is at the top of every text file and in MARKING.txt; {} \
                 binary or surface files cannot hold it inside them, so keep them with \
                 MARKING.txt.",
                self.unmarked.len()
            ));
        }
        text
    }
}

/// Why an export could not be made, with the next action (BAS-06).
#[derive(Clone, Debug, PartialEq)]
pub struct ExportError {
    pub problem: String,
    pub next_action: String,
}

impl ExportError {
    pub(crate) fn new(problem: impl Into<String>, next_action: impl Into<String>) -> Self {
        Self {
            problem: problem.into(),
            next_action: next_action.into(),
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.problem, self.next_action)
    }
}

/// The `Allrun` written into every export. Works with OpenFOAM v2406 and OpenFOAM 11.
pub const ALLRUN: &str = "#!/bin/sh
# Written by ORION: runs this case's solver. Run from a WSL terminal with OpenFOAM
# loaded (source its etc/bashrc first): ./Allrun   (or: sh Allrun)
cd \"${0%/*}\" || exit 1
. \"${WM_PROJECT_DIR:?}/bin/tools/RunFunctions\"

if command -v foamRun >/dev/null 2>&1
then
    # OpenFOAM 11 and later: foamRun runs the solver named in system/controlDict.
    runApplication foamRun
else
    runApplication \"$(getApplication)\"
fi
";

const README: &str = "This OpenFOAM case was exported by ORION.

To run it on any machine with OpenFOAM v2406 or OpenFOAM 11:
  1. Copy this folder into your Linux or WSL home folder.
  2. Open a terminal there and load OpenFOAM (for example: source /opt/openfoam2406/etc/bashrc).
  3. Run: ./Allrun   (or: sh Allrun)
The solver log is written to log.<solver>, the results to new time folders.
";

/// Top-level entries copied into the export.
const KEPT: [&str; 3] = ["system", "constant", "0"];

/// Exports `case_dir` into `dest` (created; it must not exist yet, or be an empty folder).
/// `wsl_case_dir` is the case folder as WSL names it (`/mnt/c/…`), when known, so a path to it
/// in a dictionary can be made relative too.
/// MIL-07: with a handling `marking` set, every text file in the copy starts with it (as
/// comment lines) and `MARKING.txt` holds it; with none, nothing about a marking is written.
pub fn export_case(
    case_dir: &Path,
    dest: &Path,
    wsl_case_dir: Option<&str>,
    marking: &HandlingMarking,
) -> Result<ExportReport, ExportError> {
    if !case_dir.join("system/controlDict").is_file() {
        return Err(ExportError::new(
            "Could not export the case: it has no system/controlDict.",
            "Generate the mesh and set up the case first.",
        ));
    }
    if !case_dir.join("constant/polyMesh").is_dir() {
        return Err(ExportError::new(
            "Could not export the case: it has no mesh in constant/polyMesh (a decomposed \
             mesh alone cannot be moved).",
            "Generate the mesh, or run reconstructParMesh, then export again.",
        ));
    }
    if dest.exists() {
        let empty = std::fs::read_dir(dest)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if !empty {
            return Err(ExportError::new(
                "Could not export the case: the chosen folder is not empty.",
                "Choose an empty folder or a new folder name.",
            ));
        }
    }
    if dest.starts_with(case_dir) {
        return Err(ExportError::new(
            "Could not export the case into its own folder.",
            "Choose a folder outside the case.",
        ));
    }
    let io = |what: &str, e: std::io::Error| {
        ExportError::new(
            format!(
                "Could not export the case: writing {what} failed ({}).",
                e.kind()
            ),
            "Check the folder is writable and has free space, then export again.",
        )
    };
    std::fs::create_dir_all(dest).map_err(|e| io("the export folder", e))?;

    let mut report = ExportReport::default();
    let mut names: Vec<String> = std::fs::read_dir(case_dir)
        .map_err(|e| io("the case listing", e))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned()) // path-ok: a file name, not a path
        .collect();
    names.sort();
    // A case with no `0` but a `0.orig` (tutorial style) exports it as `0`.
    let initial = if case_dir.join("0").is_dir() {
        "0"
    } else {
        "0.orig"
    };
    for name in &names {
        let keep = KEPT.contains(&name.as_str()) || name == initial;
        if !keep {
            // Run products (processor*, later times, postProcessing, logs), app bookkeeping
            // and anything else that is not a case input.
            report.left_out.push(name.clone());
            continue;
        }
        let target = if name == initial { "0" } else { name.as_str() };
        copy_tree(
            &case_dir.join(name),
            &dest.join(target),
            target,
            case_dir,
            wsl_case_dir,
            marking,
            &mut report,
        )
        .map_err(|e| io(target, e))?;
    }
    std::fs::write(dest.join("Allrun"), marked_allrun(marking)).map_err(|e| io("Allrun", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ =
            std::fs::set_permissions(dest.join("Allrun"), std::fs::Permissions::from_mode(0o755));
    }
    std::fs::write(dest.join("README.txt"), marking.mark_text(README, ""))
        .map_err(|e| io("README.txt", e))?;
    if !marking.is_empty() {
        std::fs::write(dest.join(MARKING_FILE), marking.mark_text("", ""))
            .map_err(|e| io(MARKING_FILE, e))?;
    }
    Ok(report)
}

/// MIL-07: the file beside a marked export that holds its marking.
pub const MARKING_FILE: &str = "MARKING.txt";

/// The `Allrun` with the marking as `# ` lines right after its `#!` line.
fn marked_allrun(marking: &HandlingMarking) -> String {
    if marking.is_empty() {
        return ALLRUN.to_string();
    }
    let (shebang, rest) = ALLRUN.split_once('\n').unwrap_or((ALLRUN, ""));
    format!("{shebang}\n{}", marking.mark_text(rest, "# "))
}

fn copy_tree(
    from: &Path,
    to: &Path,
    relative: &str,
    case_dir: &Path,
    wsl_case_dir: Option<&str>,
    marking: &HandlingMarking,
    report: &mut ExportReport,
) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        let mut entries: Vec<PathBuf> = std::fs::read_dir(from)?
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for entry in entries {
            let name = entry
                .file_name()
                .map(|n| n.to_string_lossy().into_owned()) // path-ok: a file name, not a path
                .unwrap_or_default();
            copy_tree(
                &entry,
                &to.join(&name),
                &format!("{relative}/{name}"),
                case_dir,
                wsl_case_dir,
                marking,
                report,
            )?;
        }
        return Ok(());
    }
    let bytes = std::fs::read(from)?;
    report.files_copied += 1;
    // Mesh and surface data can be large or binary: copied as they are.
    let surface = relative.contains("/triSurface/");
    let scan = !relative.starts_with("constant/polyMesh/") && !surface;
    // MIL-07: OpenFOAM reads `//` lines anywhere, so a text dictionary carries the marking at
    // its top (and bottom, for CUI). Surface formats (an ASCII STL must start with `solid`) and
    // binary files cannot; they are listed so the summary says MARKING.txt covers them.
    let mark = |text: String, report: &mut ExportReport| {
        if marking.is_empty() {
            text
        } else if surface {
            report.unmarked.push(relative.to_string());
            text
        } else {
            marking.mark_text(&text, "// ")
        }
    };
    match (scan, String::from_utf8(bytes)) {
        (true, Ok(text)) => {
            let text = clean_paths(&text, relative, case_dir, wsl_case_dir, report);
            let text = mark(text, report);
            std::fs::write(to, text)
        }
        (_, Ok(text)) => {
            let text = mark(text, report);
            std::fs::write(to, text)
        }
        (_, Err(e)) => {
            if !marking.is_empty() {
                report.unmarked.push(relative.to_string());
            }
            std::fs::write(to, e.into_bytes())
        }
    }
}

/// The ways an absolute path to this case can be written in a dictionary.
fn case_spellings(case_dir: &Path, wsl_case_dir: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let native = case_dir.to_string_lossy().into_owned(); // path-ok: compared, never shown
    out.push(native.replace('\\', "/"));
    out.push(native);
    if let Some(wsl) = wsl_case_dir {
        out.push(wsl.to_string());
    }
    out.retain(|s| s.len() > 1);
    out.sort_by_key(|s| std::cmp::Reverse(s.len()));
    out.dedup();
    out
}

/// Whether `line` has an absolute path: `/mnt/<drive>/`, `/home/`, `/opt/`… outside a comment,
/// or a Windows drive path `X:\` / `X:/`.
fn has_absolute_path(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or("");
    let bytes = code.as_bytes();
    for (i, w) in bytes.windows(3).enumerate() {
        let drive = w[0].is_ascii_alphabetic()
            && w[1] == b':'
            && (w[2] == b'\\' || w[2] == b'/')
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
        if drive {
            return true;
        }
    }
    [
        "\"/mnt/", " /mnt/", "\"/home/", " /home/", "\"/tmp/", " /tmp/", "\"/opt/", " /opt/",
    ]
    .iter()
    .any(|p| code.contains(p))
}

fn clean_paths(
    text: &str,
    relative: &str,
    case_dir: &Path,
    wsl_case_dir: Option<&str>,
    report: &mut ExportReport,
) -> String {
    let spellings = case_spellings(case_dir, wsl_case_dir);
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let mut line = line.to_string();
        if spellings.iter().any(|s| line.contains(s.as_str())) {
            for s in &spellings {
                line = line.replace(s.as_str(), "$FOAM_CASE");
            }
            // `$FOAM_CASE\system\x` → forward slashes after it.
            if let Some(at) = line.find("$FOAM_CASE") {
                let (head, tail) = line.split_at(at);
                line = format!("{head}{}", tail.replace('\\', "/"));
            }
            report
                .paths_made_relative
                .push((relative.to_string(), i + 1));
        }
        if has_absolute_path(&line) {
            report
                .absolute_paths_left
                .push((relative.to_string(), i + 1));
        }
        out.push_str(&line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orion-export-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn none() -> HandlingMarking {
        HandlingMarking::default()
    }

    fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    /// MIL-07: with Distribution Statement D and the export-control warning set, every file of
    /// the export carries both (a surface file through MARKING.txt beside it, as the summary
    /// says); with no marking, no marking text appears in any file.
    #[test]
    fn test_mil_07_every_exported_file_carries_the_marking() {
        use project_store::marking::{Distribution, EXPORT_CONTROL_WARNING};
        let marking = HandlingMarking {
            distribution: Some(Distribution::D),
            reason: "Critical Technology".into(),
            date: "13 Dec 2026".into(),
            office: "AFRL/RQ".into(),
            export_control: true,
            cui: false,
        };
        let statement = marking.distribution_text().unwrap();
        let case = run_case("marked");
        let dest = case.parent().unwrap().join("export");
        let report = export_case(&case, &dest, None, &marking).unwrap();
        let mut files = Vec::new();
        files_under(&dest, &mut files);
        assert!(files.iter().any(|f| f.ends_with(MARKING_FILE)));
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let surface = file.to_string_lossy().contains("triSurface"); // path-ok: test
            if surface {
                continue;
            }
            assert!(text.contains(&statement), "{file:?}");
            assert!(text.contains(EXPORT_CONTROL_WARNING), "{file:?}");
        }
        assert_eq!(
            report.unmarked,
            vec!["constant/triSurface/geometry.stl".to_string()]
        );
        assert!(report.summary("export").contains(MARKING_FILE));
        // The marking is comment lines: the dictionary itself is unchanged below them, and the
        // Allrun still starts with its `#!` line.
        let dict = std::fs::read_to_string(dest.join("0/U")).unwrap();
        assert!(dict.starts_with("// DISTRIBUTION STATEMENT D."), "{dict}");
        assert!(dict.ends_with("internalField uniform (1 0 0);\n"), "{dict}");
        let allrun = std::fs::read_to_string(dest.join("Allrun")).unwrap();
        assert!(
            allrun.starts_with("#!/bin/sh\n# DISTRIBUTION STATEMENT D."),
            "{allrun}"
        );
        let _ = std::fs::remove_dir_all(case.parent().unwrap());

        let case = run_case("unmarked");
        let dest = case.parent().unwrap().join("export");
        let report = export_case(&case, &dest, None, &none()).unwrap();
        let mut files = Vec::new();
        files_under(&dest, &mut files);
        assert!(!files.iter().any(|f| f.ends_with(MARKING_FILE)));
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            assert!(!text.contains("DISTRIBUTION STATEMENT"), "{file:?}");
            assert!(!text.contains("WARNING - This document"), "{file:?}");
        }
        assert!(report.unmarked.is_empty());
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }

    /// A case after a parallel run: inputs plus everything a run leaves behind.
    fn run_case(label: &str) -> PathBuf {
        let case = scratch(label).join("wing.case");
        write(
            &case.join("system/controlDict"),
            "application simpleFoam;\nsolver incompressibleFluid;\n",
        );
        write(
            &case.join("system/fvSchemes"),
            &format!(
                "#include \"{}/system/schemesInclude\"\n",
                case.to_string_lossy() // path-ok: test fixture
            ),
        );
        write(
            &case.join("system/snappyHexMeshDict"),
            "geometry { a.stl { type triSurfaceMesh; file \"/mnt/d/shared/a.stl\"; } }\n",
        );
        write(
            &case.join("constant/polyMesh/points"),
            "3((0 0 0)(1 0 0)(0 1 0))\n",
        );
        write(
            &case.join("constant/triSurface/geometry.stl"),
            "solid x\nendsolid x\n",
        );
        write(&case.join("0/U"), "internalField uniform (1 0 0);\n");
        write(&case.join("100/U"), "results\n");
        write(&case.join("processor0/constant/polyMesh/points"), "p\n");
        write(
            &case.join("postProcessing/residuals/0/residuals.dat"),
            "r\n",
        );
        write(&case.join("log.simpleFoam"), "log\n");
        write(&case.join(".orion-run.lock"), "lock\n");
        case
    }

    /// PRJ-07: the export holds the inputs only, with an Allrun, and no path to the old folder.
    #[test]
    fn test_prj07_export_is_clean_and_portable() {
        let case = run_case("clean");
        let dest = case.parent().unwrap().join("export");
        let report = export_case(&case, &dest, Some("/mnt/c/Users/x/wing.case"), &none()).unwrap();

        for kept in [
            "system/controlDict",
            "system/fvSchemes",
            "constant/polyMesh/points",
            "constant/triSurface/geometry.stl",
            "0/U",
            "Allrun",
            "README.txt",
        ] {
            assert!(dest.join(kept).is_file(), "{kept}");
        }
        for gone in [
            "100",
            "processor0",
            "postProcessing",
            "log.simpleFoam",
            ".orion-run.lock",
        ] {
            assert!(!dest.join(gone).exists(), "{gone}");
            assert!(report.left_out.contains(&gone.to_string()), "{gone}");
        }
        assert_eq!(report.files_copied, 6);
        // The include that named this case's own folder now uses $FOAM_CASE.
        assert_eq!(
            std::fs::read_to_string(dest.join("system/fvSchemes")).unwrap(),
            "#include \"$FOAM_CASE/system/schemesInclude\"\n"
        );
        assert_eq!(
            report.paths_made_relative,
            vec![("system/fvSchemes".to_string(), 1)]
        );
        // A file outside the case is named, not silently kept.
        assert_eq!(
            report.absolute_paths_left,
            vec![("system/snappyHexMeshDict".to_string(), 1)]
        );
        let summary = report.summary("export");
        assert!(
            summary.contains("system/snappyHexMeshDict line 1"),
            "{summary}"
        );
        assert!(summary.contains("./Allrun"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dest.join("Allrun"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111);
        }
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }

    #[test]
    fn test_wsl_spelling_of_the_case_is_made_relative() {
        let case = run_case("wsl");
        write(
            &case.join("system/fvSchemes"),
            "#include \"/mnt/c/Users/x/wing.case/system/schemesInclude\"\n",
        );
        let dest = case.parent().unwrap().join("export");
        let report = export_case(&case, &dest, Some("/mnt/c/Users/x/wing.case"), &none()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("system/fvSchemes")).unwrap(),
            "#include \"$FOAM_CASE/system/schemesInclude\"\n"
        );
        assert_eq!(report.paths_made_relative.len(), 1);
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }

    #[test]
    fn test_export_refuses_non_empty_folder_and_missing_mesh() {
        let case = run_case("refuse");
        let dest = case.parent().unwrap().join("busy");
        write(&dest.join("keep.txt"), "mine");
        let err = export_case(&case, &dest, None, &none()).unwrap_err();
        assert!(err.to_string().contains("not empty"));
        assert_eq!(
            std::fs::read_to_string(dest.join("keep.txt")).unwrap(),
            "mine"
        );

        std::fs::remove_dir_all(case.join("constant/polyMesh")).unwrap();
        let err =
            export_case(&case, &case.parent().unwrap().join("new"), None, &none()).unwrap_err();
        assert!(err.to_string().contains("constant/polyMesh"));
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }

    #[test]
    fn test_zero_orig_becomes_zero() {
        let case = run_case("orig");
        std::fs::rename(case.join("0"), case.join("0.orig")).unwrap();
        let dest = case.parent().unwrap().join("export");
        export_case(&case, &dest, None, &none()).unwrap();
        assert!(dest.join("0/U").is_file());
        assert!(!dest.join("0.orig").exists());
        let _ = std::fs::remove_dir_all(case.parent().unwrap());
    }

    #[test]
    fn test_absolute_path_detection() {
        assert!(has_absolute_path("file \"C:\\\\data\\\\a.stl\";"));
        assert!(has_absolute_path("file \"/mnt/c/a.stl\";"));
        assert!(!has_absolute_path("// see /home/me/notes"));
        assert!(!has_absolute_path(
            "div(phi,U) bounded Gauss linearUpwind grad(U);"
        ));
        assert!(!has_absolute_path(
            "file \"$FOAM_CASE/constant/triSurface/a.stl\";"
        ));
    }
}
