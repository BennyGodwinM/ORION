//! RUN-01: the one-button run. A press of Run on a case that has no mesh yet but a
//! `system/blockMeshDict` (the pitzDaily template, or any blockMesh-only case) meshes it first
//! (blockMesh, checkMesh), then starts the solver, which decomposes, solves and reconstructs
//! by itself (RUN-02, RUN-05). No manual step sits between the press and the final results.
//!
//! The template is the installed OpenFOAM's own pitzDaily tutorial, copied into the project's
//! case folder through the same backend that runs OpenFOAM, so no OpenFOAM file is shipped with
//! ORION (OpenFOAM is GPL and is driven as an external program).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use wsl2_bridge::{Backend, OpenFoamInstallation, OpenFoamVersion};

/// The "Copy pitzDaily template" button that copies the installed pitzDaily tutorial into an empty case folder.
pub const LOAD_TEMPLATE_LABEL: &str = "Copy pitzDaily template";

/// The action of the Run screen's banner when the mesh stage failed: it opens the Mesh tab.
pub const OPEN_MESH_LABEL: &str = "Open Mesh";

/// The tooltip of that button.
pub const LOAD_TEMPLATE_TIP: &str =
    "Copy the pitzDaily tutorial of the chosen OpenFOAM into this case, ready to run";

/// What the Run screen says while the one-button run is meshing before the solve.
pub const MESHING_BEFORE_RUN_TEXT: &str =
    "Meshing the case with blockMesh and checkMesh, then the solver starts by itself.";

/// What the Run screen says before Run when the case has no mesh yet.
pub const NEEDS_MESH_TEXT: &str =
    "This case has no mesh yet. Run makes the mesh first, then solves.";

/// A template copy that takes longer than this is stopped (a tutorial is a few small files).
const COPY_TIMEOUT: Duration = Duration::from_secs(120);

/// Where the stage of a one-button run stands. `Meshing` is the only stage that runs ahead of
/// the solver session, which carries decomposing, solving and reconstructing itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipelineStage {
    /// blockMesh and checkMesh are running; the solver starts when they pass.
    Meshing,
    /// Cancel was clicked; the mesher is ending and the solver will not start.
    Cancelling,
}

/// Whether a press of Run has to mesh first: the case has no mesh, has a `blockMeshDict`, and
/// has no `snappyHexMeshDict` (a snappy case is meshed on the Mesh tab, which holds its
/// settings). A case with only a decomposed mesh is never meshed again, as that would delete
/// its processor folders.
pub fn needs_block_mesh(case_dir: &Path) -> bool {
    let poly_mesh = case_dir.join("constant/polyMesh");
    let has_mesh = poly_mesh.join("faces").is_file() || poly_mesh.join("faces.gz").is_file();
    !has_mesh
        && case_dir.join("system/blockMeshDict").is_file()
        && !case_dir.join("system/snappyHexMeshDict").is_file()
        && !has_decomposed_mesh(case_dir)
}

fn has_decomposed_mesh(case_dir: &Path) -> bool {
    std::fs::read_dir(case_dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.starts_with("processor") && e.path().join("constant/polyMesh").is_dir())
                || name.starts_with("processors")
        })
    })
}

/// The pitzDaily tutorial's folder inside an installation, as a Linux path.
pub fn tutorial_source(installation: &OpenFoamInstallation) -> String {
    let relative = match installation.version {
        OpenFoamVersion::V2406 => "tutorials/incompressible/simpleFoam/pitzDaily",
        OpenFoamVersion::V11 => "tutorials/incompressibleFluid/pitzDailySteady",
    };
    format!("{}/{relative}", installation.path.trim_end_matches('/'))
}

/// Why the template cannot be copied into `case_dir`, or `None` when it can: a case folder that
/// already holds a case is never overwritten.
pub fn template_refusal(case_dir: &Path) -> Option<String> {
    if case_dir.join("system").exists() {
        return Some(
            "This case folder already holds a case, so the template was not copied. Choose or \
             create an empty case folder, then load the template again."
                .to_string(),
        );
    }
    None
}

/// Copies the installation's pitzDaily tutorial into `case_dir` (made if missing) with `cp -r`
/// run by `backend` — argument by argument, never through a shell string. Returns the error
/// text (naming the next action) on failure or cancellation.
pub fn clone_template(
    backend: &mut dyn Backend,
    installation: &OpenFoamInstallation,
    case_dir: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if let Some(reason) = template_refusal(case_dir) {
        return Err(reason);
    }
    std::fs::create_dir_all(case_dir).map_err(|e| {
        format!("The case folder could not be created ({e}). Check the project folder is writable.")
    })?;
    let target = wsl2_bridge::windows_to_wsl_path(case_dir).map_err(|e| e.to_string())?;
    let source = format!("{}/.", tutorial_source(installation));
    backend
        .start(
            &installation.distribution,
            "cp",
            &["-r".to_string(), source, target],
        )
        .map_err(|e| {
            format!(
                "The template could not be copied ({}). Open Settings > OpenFOAM and check the \
                 installation.",
                e.describe()
            )
        })?;
    let deadline = Instant::now() + COPY_TIMEOUT;
    let mut tail = String::new();
    loop {
        for line in backend.poll_output() {
            tail = line;
        }
        if let Some(code) = backend.try_wait() {
            let code = code.map_err(|e| {
                format!(
                    "The template copy could not be waited for ({}). Try loading it again.",
                    e.describe()
                )
            })?;
            if code != 0 {
                return Err(format!(
                    "The template copy failed with exit code {code}: {tail}. Check that this \
                     OpenFOAM installation ships its tutorials, or choose another one in \
                     Settings > OpenFOAM."
                ));
            }
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = backend.cancel();
            return Err("The template copy was cancelled. Load it again when ready.".to_string());
        }
        if Instant::now() > deadline {
            let _ = backend.cancel();
            return Err(
                "The template copy took more than 2 minutes and was stopped. Try loading it \
                 again."
                    .to_string(),
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_case(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("orion-run-pipeline-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("system")).unwrap();
        dir
    }

    /// RUN-01 — Given a case with a blockMeshDict and no mesh, When Run is pressed, Then the
    /// pipeline meshes first; a meshed case, a snappy case and a decomposed case are not.
    #[test]
    fn test_run_01_needs_block_mesh_only_for_an_unmeshed_blockmesh_case() {
        let dir = temp_case("needs");
        assert!(!needs_block_mesh(&dir), "no blockMeshDict: nothing to mesh");
        std::fs::write(dir.join("system/blockMeshDict"), "x").unwrap();
        assert!(needs_block_mesh(&dir));
        std::fs::write(dir.join("system/snappyHexMeshDict"), "x").unwrap();
        assert!(
            !needs_block_mesh(&dir),
            "a snappy case meshes on the Mesh tab"
        );
        std::fs::remove_file(dir.join("system/snappyHexMeshDict")).unwrap();
        std::fs::create_dir_all(dir.join("processor0/constant/polyMesh")).unwrap();
        assert!(
            !needs_block_mesh(&dir),
            "meshing would delete the processor folders"
        );
        std::fs::remove_dir_all(dir.join("processor0")).unwrap();
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::write(dir.join("constant/polyMesh/faces"), "x").unwrap();
        assert!(!needs_block_mesh(&dir), "already meshed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RUN-01 — the template is each version's own pitzDaily tutorial.
    #[test]
    fn test_run_01_tutorial_source_per_version() {
        let v2406 = OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406/",
            OpenFoamVersion::V2406,
        );
        assert_eq!(
            tutorial_source(&v2406),
            "/usr/lib/openfoam/openfoam2406/tutorials/incompressible/simpleFoam/pitzDaily"
        );
        let v11 = OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11);
        assert_eq!(
            tutorial_source(&v11),
            "/opt/openfoam11/tutorials/incompressibleFluid/pitzDailySteady"
        );
    }

    /// RUN-01 — a case folder that already holds a case is never overwritten.
    #[test]
    fn test_run_01_template_refuses_a_folder_that_holds_a_case() {
        let dir = temp_case("refusal");
        let reason = template_refusal(&dir).expect("refused");
        assert!(reason.contains("already holds a case"), "{reason}");
        assert!(
            reason.contains("empty case folder"),
            "names the next action"
        );
        std::fs::remove_dir_all(dir.join("system")).unwrap();
        assert!(template_refusal(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
