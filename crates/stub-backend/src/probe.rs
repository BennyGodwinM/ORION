//! Epic 5VCJdAl: a fixed stand-in for `wsl2_bridge::installation::WslProbe` — the same
//! `InstallationProbe` interface, answering from an in-memory list of distributions and
//! installation folders, so fast tests can drive Settings > OpenFOAM and the CLI's resolution
//! without WSL2. Cloned handles share the list, so a test can "install" OpenFOAM after the
//! screen opened (TOR-04-YAONFMQ) or remove the chosen one (TOR-04-wjEjkTu).

use std::sync::{Arc, Mutex};
use wsl2_bridge::installation::{
    FolderProbe, FoundInstallation, InstallationProbe, ProbeError, STANDARD_LOCATIONS,
};

#[derive(Clone, Debug, Default)]
struct Distribution {
    name: String,
    /// (folder, WM_PROJECT_VERSION) of every folder holding an `etc/bashrc`.
    folders: Vec<(String, String)>,
    /// When set, looking inside the distribution fails with this message.
    failure: Option<String>,
    /// The distribution has no bash (docker-desktop and similar).
    no_shell: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FixtureProbe {
    distributions: Arc<Mutex<Vec<Distribution>>>,
    /// When set, listing distributions fails like a missing `wsl.exe`.
    wsl_missing: Arc<Mutex<bool>>,
    /// How many times `detect` has been called (each detection pass calls it per distribution).
    pub detect_calls: Arc<Mutex<usize>>,
    /// How long listing the distributions takes (a slow WSL2 start), so a test can see the
    /// screen's loading state.
    delay: Arc<Mutex<std::time::Duration>>,
}

impl FixtureProbe {
    /// No WSL2 distribution at all.
    pub fn new() -> Self {
        Self::default()
    }

    /// The reference machine: "Ubuntu" with v2406 and 11 at their standard locations.
    pub fn reference() -> Self {
        Self::new()
            .with_install("Ubuntu", "/usr/lib/openfoam/openfoam2406", "v2406")
            .with_install("Ubuntu", "/opt/openfoam11", "11")
    }

    /// Adds `distribution` (with nothing installed) if it is not there yet.
    pub fn with_distribution(self, distribution: &str) -> Self {
        self.add_distribution(distribution);
        self
    }

    pub fn with_install(self, distribution: &str, folder: &str, project_version: &str) -> Self {
        self.install(distribution, folder, project_version);
        self
    }

    pub fn add_distribution(&self, distribution: &str) {
        let mut list = self.distributions.lock().unwrap();
        if !list.iter().any(|d| d.name == distribution) {
            list.push(Distribution {
                name: distribution.to_string(),
                ..Distribution::default()
            });
        }
    }

    /// "Installs" an OpenFOAM folder (one with an `etc/bashrc` setting `project_version`).
    pub fn install(&self, distribution: &str, folder: &str, project_version: &str) {
        self.add_distribution(distribution);
        let mut list = self.distributions.lock().unwrap();
        let d = list.iter_mut().find(|d| d.name == distribution).unwrap();
        d.folders.retain(|(f, _)| f != folder);
        d.folders
            .push((folder.to_string(), project_version.to_string()));
    }

    /// Removes an installation folder.
    pub fn uninstall(&self, distribution: &str, folder: &str) {
        let mut list = self.distributions.lock().unwrap();
        if let Some(d) = list.iter_mut().find(|d| d.name == distribution) {
            d.folders.retain(|(f, _)| f != folder);
        }
    }

    /// Looking inside `distribution` fails with `message` (e.g. its disk is missing).
    pub fn fail_distribution(&self, distribution: &str, message: &str) {
        self.add_distribution(distribution);
        let mut list = self.distributions.lock().unwrap();
        let d = list.iter_mut().find(|d| d.name == distribution).unwrap();
        d.failure = Some(message.to_string());
    }

    pub fn set_delay(&self, delay: std::time::Duration) {
        *self.delay.lock().unwrap() = delay;
    }

    /// Adds a distribution with no bash shell (a utility distribution).
    pub fn add_shell_less_distribution(&self, distribution: &str) {
        self.add_distribution(distribution);
        let mut list = self.distributions.lock().unwrap();
        let d = list.iter_mut().find(|d| d.name == distribution).unwrap();
        d.no_shell = true;
    }

    pub fn set_wsl_missing(&self, missing: bool) {
        *self.wsl_missing.lock().unwrap() = missing;
    }
}

/// Whether `folder` sits at one of `STANDARD_LOCATIONS` (a glob of the form `<prefix>*`).
fn is_standard(folder: &str) -> bool {
    STANDARD_LOCATIONS.iter().any(|glob| {
        let prefix = glob.trim_end_matches('*');
        folder
            .strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
    })
}

impl InstallationProbe for FixtureProbe {
    fn distributions(&self) -> Result<Vec<String>, ProbeError> {
        let delay = *self.delay.lock().unwrap();
        std::thread::sleep(delay);
        if *self.wsl_missing.lock().unwrap() {
            return Err(ProbeError::WslMissing);
        }
        Ok(self
            .distributions
            .lock()
            .unwrap()
            .iter()
            .map(|d| d.name.clone())
            .collect())
    }

    fn detect(&self, distribution: &str) -> Result<Vec<FoundInstallation>, ProbeError> {
        *self.detect_calls.lock().unwrap() += 1;
        let list = self.distributions.lock().unwrap();
        let d = list
            .iter()
            .find(|d| d.name == distribution)
            .ok_or_else(|| ProbeError::Failed(format!("no distribution '{distribution}'")))?;
        if d.no_shell {
            return Err(ProbeError::NoShell);
        }
        if let Some(message) = &d.failure {
            return Err(ProbeError::Failed(message.clone()));
        }
        Ok(d.folders
            .iter()
            .filter(|(folder, _)| is_standard(folder))
            .map(|(folder, version)| FoundInstallation {
                project_version: version.clone(),
                path: folder.clone(),
            })
            .collect())
    }

    fn probe_folder(&self, distribution: &str, folder: &str) -> Result<FolderProbe, ProbeError> {
        let list = self.distributions.lock().unwrap();
        let d = list
            .iter()
            .find(|d| d.name == distribution)
            .ok_or_else(|| ProbeError::Failed(format!("no distribution '{distribution}'")))?;
        if let Some(message) = &d.failure {
            return Err(ProbeError::Failed(message.clone()));
        }
        let folder = folder.trim_end_matches('/');
        Ok(d.folders
            .iter()
            .find(|(f, _)| f == folder)
            .map(|(f, v)| {
                FolderProbe::Found(FoundInstallation {
                    project_version: v.clone(),
                    path: f.clone(),
                })
            })
            .unwrap_or(FolderProbe::NoBashrc))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wsl2_bridge::installation::detect_all;

    /// TOR-04-pSBKRkN: a distribution without bash (docker-desktop and similar) is not listed —
    /// neither as a distribution nor as an error.
    #[test]
    fn test_tor_04_psbkrkn_shell_less_distribution_is_not_listed() {
        let probe = FixtureProbe::reference();
        probe.add_shell_less_distribution("docker-desktop");
        let detection = detect_all(&probe).unwrap();
        let names: Vec<&str> = detection
            .distributions
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(names, ["Ubuntu"]);
    }

    #[test]
    fn test_fixture_detects_only_standard_locations() {
        let probe = FixtureProbe::reference().with_install(
            "Ubuntu",
            "/home/cfd/OpenFOAM/OpenFOAM-11",
            "11",
        );
        let detection = detect_all(&probe).unwrap();
        let keys: Vec<_> = detection
            .installations()
            .iter()
            .map(|i| i.display())
            .collect();
        assert_eq!(
            keys,
            [
                "OpenFOAM v2406 at /usr/lib/openfoam/openfoam2406",
                "OpenFOAM 11 at /opt/openfoam11"
            ]
        );
        assert!(matches!(
            probe.probe_folder("Ubuntu", "/home/cfd/OpenFOAM/OpenFOAM-11"),
            Ok(FolderProbe::Found(_))
        ));
        assert_eq!(
            probe.probe_folder("Ubuntu", "/home/cfd/notes"),
            Ok(FolderProbe::NoBashrc)
        );
    }
}
