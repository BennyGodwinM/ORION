//! ADV-34: a CHEMKIN mechanism converted into OpenFOAM's `reactions` and thermo files by the
//! installation's own `chemkinToFoam` (run through the backend that runs OpenFOAM), then checked
//! and imported like any OpenFOAM chemistry (`case_writer::chemistry_import`).
//!
//! `chemkinToFoam` takes the CHEMKIN reaction file, the CHEMKIN thermodynamics file and a
//! transport file in OpenFOAM's dictionary format (one Sutherland entry per species); the three
//! are copied into a scratch folder under fixed names, so no user text reaches the command line.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use case_writer::chemistry_import::{import_chemistry, ImportedChemistry};
use wsl2_bridge::{Backend, OpenFoamInstallation};

/// A conversion that takes longer than this is stopped (a mechanism of hundreds of species
/// converts in seconds).
const CONVERT_TIMEOUT: Duration = Duration::from_secs(120);

/// The three files a CHEMKIN import needs.
#[derive(Clone, Debug)]
pub struct ChemkinFiles {
    /// The CHEMKIN reaction mechanism (`chem.inp`).
    pub mechanism: PathBuf,
    /// The CHEMKIN thermodynamics (`therm.dat`).
    pub thermo: PathBuf,
    /// The transport file in OpenFOAM's dictionary format.
    pub transport: PathBuf,
}

/// The argv of `chemkinToFoam` for the files copied into `work` (a WSL path).
pub fn chemkin_to_foam_args(work: &str) -> Vec<String> {
    ["chem.inp", "therm.dat", "transport", "reactions", "thermo"]
        .iter()
        .map(|f| format!("{work}/{f}"))
        .collect()
}

/// Converts and imports `files` with `chemkinToFoam` run by `backend` in a fresh scratch folder
/// under `scratch_parent`. Returns the error text (naming the next action) on failure.
pub fn import_chemkin(
    backend: &mut dyn Backend,
    installation: &OpenFoamInstallation,
    files: &ChemkinFiles,
    scratch_parent: &Path,
    cancel: &AtomicBool,
) -> Result<ImportedChemistry, String> {
    let work = scratch_parent.join(format!("orion-chemkin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| {
        format!("The conversion folder could not be created ({e}). Check the disk is writable.")
    })?;
    let result = convert_in(backend, installation, files, &work, cancel);
    let _ = std::fs::remove_dir_all(&work);
    let (reactions, thermo) = result?;
    import_chemistry(&reactions, &thermo).map_err(|e| e.to_string())
}

fn convert_in(
    backend: &mut dyn Backend,
    installation: &OpenFoamInstallation,
    files: &ChemkinFiles,
    work: &Path,
    cancel: &AtomicBool,
) -> Result<(String, String), String> {
    for (from, to, what) in [
        (&files.mechanism, "chem.inp", "reaction"),
        (&files.thermo, "therm.dat", "thermodynamics"),
        (&files.transport, "transport", "transport"),
    ] {
        std::fs::copy(from, work.join(to)).map_err(|e| {
            format!("The CHEMKIN {what} file could not be read ({e}). Choose the file again.")
        })?;
    }
    let wsl = wsl2_bridge::windows_to_wsl_path(work).map_err(|e| e.to_string())?;
    backend
        .start(
            &installation.distribution,
            "chemkinToFoam",
            &chemkin_to_foam_args(&wsl),
        )
        .map_err(|e| {
            format!(
                "chemkinToFoam could not be started ({}). Open Settings > OpenFOAM and check \
                 the installation.",
                e.describe()
            )
        })?;
    let deadline = Instant::now() + CONVERT_TIMEOUT;
    let mut tail: Vec<String> = Vec::new();
    loop {
        for line in backend.poll_output() {
            tail.push(line);
            if tail.len() > 12 {
                tail.remove(0);
            }
        }
        if let Some(code) = backend.try_wait() {
            let code = code.map_err(|e| {
                format!(
                    "chemkinToFoam could not be waited for ({}). Try the import again.",
                    e.describe()
                )
            })?;
            if code != 0 {
                let why = tail
                    .iter()
                    .rev()
                    .find(|l| {
                        l.contains("FOAM FATAL") || l.contains("Cannot") || l.contains("cannot")
                    })
                    .or(tail.last())
                    .cloned()
                    .unwrap_or_default();
                return Err(format!(
                    "chemkinToFoam failed with exit code {code}: {why}. Check that the \
                     mechanism, thermodynamics and transport files belong together (the \
                     transport file is an OpenFOAM dictionary), or import OpenFOAM reactions \
                     and thermo files instead."
                ));
            }
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = backend.cancel();
            return Err("The CHEMKIN conversion was cancelled. Import again when ready.".into());
        }
        if Instant::now() > deadline {
            let _ = backend.cancel();
            return Err(
                "The CHEMKIN conversion took more than 2 minutes and was stopped. Try a smaller \
                 mechanism, or convert it by hand with chemkinToFoam and import the two OpenFOAM \
                 files."
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let read = |name: &str| {
        std::fs::read_to_string(work.join(name)).map_err(|e| {
            format!("chemkinToFoam wrote no {name} file ({e}). Check the three input files.")
        })
    };
    Ok((read("reactions")?, read("thermo")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADV-34: the conversion command names only the fixed scratch file names.
    #[test]
    fn test_adv_34_chemkin_command_uses_fixed_names() {
        let args = chemkin_to_foam_args("/mnt/c/Temp/orion-chemkin-1");
        assert_eq!(args.len(), 5);
        assert_eq!(args[0], "/mnt/c/Temp/orion-chemkin-1/chem.inp");
        assert_eq!(args[4], "/mnt/c/Temp/orion-chemkin-1/thermo");
    }

    /// ADV-34: a missing input file is reported with the next action, before anything runs.
    #[test]
    fn test_adv_34_missing_chemkin_file_is_reported() {
        let mut backend = stub_backend::StubBackend::default();
        let installation = OpenFoamInstallation::new(
            "Ubuntu",
            "/usr/lib/openfoam/openfoam2406",
            wsl2_bridge::OpenFoamVersion::V2406,
        );
        let missing = PathBuf::from("/definitely/not/here.inp");
        let files = ChemkinFiles {
            mechanism: missing.clone(),
            thermo: missing.clone(),
            transport: missing,
        };
        let e = import_chemkin(
            &mut backend,
            &installation,
            &files,
            &std::env::temp_dir(),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert!(
            e.contains("could not be read") && e.contains("Choose the file again"),
            "{e}"
        );
    }
}
