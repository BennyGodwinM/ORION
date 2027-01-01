//! Epic 5VCJdAl: the OpenFOAM installations ORION can drive — finding them in WSL2
//! distributions, checking a folder the user chose, and the per-version "dialect" (which
//! solver program runs a steady incompressible case).
//!
//! **Security (TOR-04-jhW5K1V):** every probe is a fixed `bash -c` script. Distribution names
//! and installation paths reach WSL2 only as separate `wsl.exe` arguments or as the script's
//! positional parameters (`"$1"`) — never inside the script text — so shell characters in a
//! path are never run as commands.

use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};

/// The OpenFOAM versions ORION drives (RUN-03 / RUN-04). Any other version found is
/// refused by name rather than guessed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OpenFoamVersion {
    /// ESI OpenFOAM v2406 — `simpleFoam`.
    #[serde(rename = "v2406")]
    V2406,
    /// The OpenFOAM Foundation's OpenFOAM 11 — `foamRun` with the `incompressibleFluid` module.
    #[serde(rename = "11")]
    V11,
}

/// The OpenFOAM 11 solver module a steady incompressible case runs with.
pub const INCOMPRESSIBLE_FLUID_MODULE: &str = "incompressibleFluid";

impl OpenFoamVersion {
    /// The installation's own `WM_PROJECT_VERSION` → a supported version, or `None`.
    pub fn from_project_version(version: &str) -> Option<Self> {
        match version.trim() {
            "v2406" => Some(Self::V2406),
            "11" => Some(Self::V11),
            _ => None,
        }
    }

    /// The short label used in `<distribution>:<version>` keys and `--openfoam`: `v2406`, `11`.
    pub fn label(self) -> &'static str {
        match self {
            Self::V2406 => "v2406",
            Self::V11 => "11",
        }
    }

    /// The name shown on screen: "OpenFOAM v2406", "OpenFOAM 11".
    pub fn display_name(self) -> &'static str {
        match self {
            Self::V2406 => ui_text::tr!("wsl2_bridge.installation.openfoam_v2406"),
            Self::V11 => ui_text::tr!("wsl2_bridge.installation.openfoam_11"),
        }
    }

    /// TOR-04-FYjFDY2: the program (and its leading arguments) that solves a steady
    /// incompressible case in this version — `simpleFoam` for v2406, `foamRun -solver
    /// incompressibleFluid` for OpenFOAM 11.
    pub fn solver_command(self) -> SolverCommand {
        match self {
            Self::V2406 => SolverCommand {
                program: "simpleFoam",
                args: Vec::new(),
            },
            Self::V11 => SolverCommand {
                program: "foamRun",
                args: vec![
                    "-solver".to_string(),
                    INCOMPRESSIBLE_FLUID_MODULE.to_string(),
                ],
            },
        }
    }
}

impl OpenFoamVersion {
    /// PHY-10 / VER-01: the command that runs a case whose `controlDict` names `application`
    /// (the v2406 application): that application in v2406, `foamRun -solver <module>` in
    /// OpenFOAM 11. In v2406 an application of `V2406_ONLY_APPLICATIONS` runs as itself too.
    /// `None` (or an application this version's tables do not know) gives `solver_command()`,
    /// the steady incompressible solver.
    pub fn solver_command_for(self, application: Option<&str>) -> SolverCommand {
        let application = application.map(str::trim);
        let known = SOLVER_APPLICATIONS
            .iter()
            .find(|(name, _)| Some(*name) == application);
        match self {
            Self::V2406 => known
                .map(|(name, _)| *name)
                .or_else(|| {
                    V2406_ONLY_APPLICATIONS
                        .into_iter()
                        .find(|name| Some(*name) == application)
                })
                .map(|program| SolverCommand {
                    program,
                    args: Vec::new(),
                }),
            Self::V11 => known.map(|(_, module)| SolverCommand {
                program: "foamRun",
                args: vec!["-solver".to_string(), module.to_string()],
            }),
        }
        .unwrap_or_else(|| self.solver_command())
    }
}

/// PHY-10: each v2406 application Case Setup writes cases for, with the OpenFOAM 11 `foamRun`
/// solver module that runs the same case.
pub const SOLVER_APPLICATIONS: [(&str, &str); 10] = [
    ("simpleFoam", INCOMPRESSIBLE_FLUID_MODULE),
    ("pimpleFoam", INCOMPRESSIBLE_FLUID_MODULE),
    ("icoFoam", INCOMPRESSIBLE_FLUID_MODULE),
    ("rhoSimpleFoam", "fluid"),
    ("rhoPimpleFoam", "fluid"),
    ("buoyantSimpleFoam", "fluid"),
    ("buoyantPimpleFoam", "fluid"),
    ("rhoCentralFoam", "shockFluid"),
    ("interFoam", "incompressibleVoF"),
    ("reactingFoam", "multicomponentFluid"),
];

/// VER-01: further v2406 solvers that ORION's own case generators name, or that an imported
/// case may name. A fixed list, so that a case file never chooses an arbitrary program.
pub const V2406_ONLY_APPLICATIONS: [&str; 16] = [
    "DPMFoam",
    "buoyantBoussinesqPimpleFoam",
    "buoyantBoussinesqSimpleFoam",
    "chtMultiRegionFoam",
    "chtMultiRegionSimpleFoam",
    "interIsoFoam",
    "interPhaseChangeFoam",
    "laplacianFoam",
    "pisoFoam",
    "porousSimpleFoam",
    "potentialFoam",
    "scalarTransportFoam",
    "sonicFoam",
    "SRFSimpleFoam",
    "uncoupledKinematicParcelFoam",
    "nonNewtonianIcoFoam",
];

/// A solver program and the arguments that come before the case arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverCommand {
    pub program: &'static str,
    pub args: Vec<String>,
}

/// One OpenFOAM installation inside one WSL2 distribution.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpenFoamInstallation {
    pub distribution: String,
    /// The installation folder as a Linux path (the folder that contains `etc/bashrc`).
    pub path: String,
    pub version: OpenFoamVersion,
}

impl OpenFoamInstallation {
    pub fn new(
        distribution: impl Into<String>,
        path: impl Into<String>,
        version: OpenFoamVersion,
    ) -> Self {
        Self {
            distribution: distribution.into(),
            path: path.into(),
            version,
        }
    }

    /// The environment file the bridge sources before every program.
    pub fn bashrc(&self) -> String {
        format!("{}/etc/bashrc", self.path.trim_end_matches('/'))
    }

    /// `<distribution>:<version>` — how `--openfoam` and error messages name it.
    pub fn key(&self) -> String {
        format!("{}:{}", self.distribution, self.version.label())
    }

    /// "OpenFOAM 11 at /opt/openfoam11".
    pub fn display(&self) -> String {
        ui_text::tr!(
            "wsl2_bridge.installation.at",
            display_name = self.version.display_name(),
            path = self.path
        )
    }

    /// Whether this is the same installation as `other` (same distribution and folder).
    pub fn same_place(&self, other: &OpenFoamInstallation) -> bool {
        self.distribution == other.distribution
            && self.path.trim_end_matches('/') == other.path.trim_end_matches('/')
    }
}

/// The standard install locations, as globs inside the distribution.
pub const STANDARD_LOCATIONS: [&str; 2] = ["/usr/lib/openfoam/openfoam*", "/opt/openfoam*"];

/// Lists every standard-location installation as `<WM_PROJECT_VERSION>\t<folder>` lines. Each
/// environment file is sourced in its own subshell with cleared positional parameters (OpenFOAM's
/// `etc/bashrc` reads arguments as overrides) and its output discarded. No user data in it.
pub const DETECT_SCRIPT: &str = r#"for __sf_f in /usr/lib/openfoam/openfoam*/etc/bashrc /opt/openfoam*/etc/bashrc; do [ -f "$__sf_f" ] || continue; __sf_d="${__sf_f%/etc/bashrc}"; __sf_v=$( set --; . "$__sf_f" >/dev/null 2>&1; printf '%s' "$WM_PROJECT_VERSION" ); printf '%s\t%s\n' "$__sf_v" "$__sf_d"; done"#;

/// Checks one folder (the script's `$1`): prints `NOBASHRC` when it has no `etc/bashrc`,
/// otherwise `<WM_PROJECT_VERSION>\t<folder>`. The folder is only ever a positional parameter.
pub const FOLDER_PROBE_SCRIPT: &str = r#"__sf_d="$1"; set --; if [ ! -f "$__sf_d/etc/bashrc" ]; then printf 'NOBASHRC\n'; exit 0; fi; __sf_v=$( . "$__sf_d/etc/bashrc" >/dev/null 2>&1; printf '%s' "$WM_PROJECT_VERSION" ); printf '%s\t%s\n' "$__sf_v" "$__sf_d""#;

/// `$0` for the probe scripts.
pub const PROBE_SCRIPT_NAME: &str = "orion-probe";

/// The marker `FOLDER_PROBE_SCRIPT` prints for a folder without `etc/bashrc`.
pub const NO_BASHRC_MARKER: &str = "NOBASHRC";

/// `wsl.exe` arguments that run `DETECT_SCRIPT` in `distribution`.
pub fn detect_argv(distribution: &str) -> Vec<String> {
    probe_argv(distribution, DETECT_SCRIPT, None)
}

/// Runs a probe script under `bash` when the distribution has it, through a fixed `sh` wrapper
/// that prints `NO_BASH_MARKER` instead when it does not (docker-desktop and similar utility
/// distributions) — so such a distribution is skipped, not shown as an error. The script, its
/// `$0` and the folder are positional parameters of the wrapper, never part of its text.
pub const SHELL_WRAPPER: &str = r#"__sf_s="$1"; shift; if command -v bash >/dev/null 2>&1; then exec bash -c "$__sf_s" "$@"; else printf '%s\n' __SF_NO_BASH__; fi"#;

/// What `SHELL_WRAPPER` prints for a distribution without `bash`.
pub const NO_BASH_MARKER: &str = "__SF_NO_BASH__";

fn probe_argv(distribution: &str, script: &str, folder: Option<&str>) -> Vec<String> {
    let mut argv = vec![
        "-d".to_string(),
        distribution.to_string(),
        "--exec".to_string(),
        "sh".to_string(),
        "-c".to_string(),
        SHELL_WRAPPER.to_string(),
        "orion-shell".to_string(),
        script.to_string(),
        PROBE_SCRIPT_NAME.to_string(),
    ];
    argv.extend(folder.map(str::to_string));
    argv
}

/// `wsl.exe` arguments that run `FOLDER_PROBE_SCRIPT` on `folder` in `distribution` — the
/// folder is its own argument after the fixed script.
pub fn folder_probe_argv(distribution: &str, folder: &str) -> Vec<String> {
    probe_argv(distribution, FOLDER_PROBE_SCRIPT, Some(folder))
}

/// One `<version>\t<folder>` line a probe printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundInstallation {
    /// The installation's own `WM_PROJECT_VERSION` (empty if its environment set none).
    pub project_version: String,
    pub path: String,
}

impl FoundInstallation {
    /// The supported installation this is, or `None` for another version.
    pub fn supported(&self, distribution: &str) -> Option<OpenFoamInstallation> {
        OpenFoamVersion::from_project_version(&self.project_version)
            .map(|v| OpenFoamInstallation::new(distribution, self.path.clone(), v))
    }
}

/// Parses a probe's `<version>\t<folder>` lines; other lines (warnings) are ignored.
pub fn parse_probe_output(text: &str) -> Vec<FoundInstallation> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            let (version, path) = line.split_once('\t')?;
            if !path.starts_with('/') {
                return None;
            }
            Some(FoundInstallation {
                project_version: version.trim().to_string(),
                path: path.to_string(),
            })
        })
        .collect()
}

/// Decodes text `wsl.exe` itself printed: its own messages are UTF-16LE, a program's output is
/// UTF-8. Embedded NULs or a byte-order mark mean UTF-16.
pub fn decode_wsl_text(bytes: &[u8]) -> String {
    let looks_utf16 = bytes.starts_with(&[0xFF, 0xFE])
        || (bytes.len() >= 2 && bytes.iter().skip(1).step_by(2).take(8).all(|b| *b == 0));
    if looks_utf16 && bytes.len() >= 2 {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        text.trim_start_matches('\u{feff}').to_string()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// The WSL2 distributions in `wsl.exe --list --verbose` output (UTF-16LE): every row whose
/// VERSION column is 2, default marker `*` removed.
pub fn parse_wsl_list_verbose(bytes: &[u8]) -> Vec<String> {
    let text = decode_wsl_text(bytes);
    let mut lines = text.lines();
    // The header row (NAME STATE VERSION) — localized, so it is skipped by position.
    lines.next();
    lines
        .filter_map(|line| {
            let line = line
                .trim_end_matches('\r')
                .trim_start_matches([' ', '*'])
                .trim();
            let mut columns = line.split_whitespace();
            let version = line.split_whitespace().last()?;
            let name = columns.next()?;
            (version == "2" && !name.is_empty()).then(|| name.to_string())
        })
        .collect()
}

/// `wsl.exe --list --verbose` printing this means no distribution is installed (exit non-zero).
fn is_no_distribution_message(text: &str) -> bool {
    text.contains("no installed distributions") || text.contains("WSL_E_DEFAULT_DISTRO_NOT_FOUND")
}

/// Why distributions or installations could not be looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// `wsl.exe` is not installed (WSL is not enabled on this computer).
    WslMissing,
    /// `wsl.exe` or the probe failed; the text says why.
    Failed(String),
    /// The distribution has no `bash` (docker-desktop and similar utility distributions): it
    /// cannot hold an OpenFOAM installation and is not listed.
    NoShell,
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProbeError::WslMissing => write!(
                f,
                "{}",
                ui_text::tr!("wsl2_bridge.installation.wsl_is_not_installed_on_this")
            ),
            ProbeError::NoShell => write!(
                f,
                "{}",
                ui_text::tr!("wsl2_bridge.installation.the_distribution_has_no_bash_shell")
            ),
            ProbeError::Failed(message) => write!(f, "{message}"),
        }
    }
}

/// What checking one chosen folder found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderProbe {
    /// The folder has no `etc/bashrc` (TOR-04-N2PnXRl).
    NoBashrc,
    /// It has one, and this is the version its environment sets.
    Found(FoundInstallation),
}

/// Finding WSL2 distributions and the OpenFOAM installations in them. `WslProbe` is the real
/// one; tests use `stub_backend::FixtureProbe` with the same interface.
pub trait InstallationProbe: Send + Sync {
    /// The installed WSL2 distributions (empty when there are none).
    fn distributions(&self) -> Result<Vec<String>, ProbeError>;
    /// The installations at the standard locations inside `distribution`.
    fn detect(&self, distribution: &str) -> Result<Vec<FoundInstallation>, ProbeError>;
    /// Checks one folder (a Linux path) inside `distribution`.
    fn probe_folder(&self, distribution: &str, folder: &str) -> Result<FolderProbe, ProbeError>;
}

/// The real probe: runs `wsl.exe` with argument lists only.
#[derive(Clone, Copy, Debug, Default)]
pub struct WslProbe;

fn run_wsl(argv: &[String]) -> Result<std::process::Output, ProbeError> {
    let mut cmd = Command::new("wsl.exe");
    for a in argv {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::null());
    cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ProbeError::WslMissing
        } else {
            ProbeError::Failed(e.to_string())
        }
    })
}

/// The first meaningful line of a failed `wsl.exe` run's own message.
fn failure_text(output: &std::process::Output) -> String {
    let stderr = decode_wsl_text(&output.stderr);
    let stdout = decode_wsl_text(&output.stdout);
    let message = stderr
        .lines()
        .chain(stdout.lines())
        .map(str::trim)
        // `wsl.exe` warns about Windows PATH entries it cannot translate; never the cause.
        .find(|l| !l.is_empty() && !l.starts_with("wsl: Failed to translate"))
        .unwrap_or("")
        .to_string();
    if message.is_empty() {
        ui_text::tr!(
            "wsl2_bridge.installation.wsl_exe_exited_with_code",
            code = output.status.code().unwrap_or(-1)
        )
    } else {
        message
    }
}

fn has_no_bash_marker(stdout: &[u8]) -> bool {
    String::from_utf8_lossy(stdout)
        .lines()
        .any(|l| l.trim() == NO_BASH_MARKER)
}

impl InstallationProbe for WslProbe {
    fn distributions(&self) -> Result<Vec<String>, ProbeError> {
        let output = run_wsl(&["--list".to_string(), "--verbose".to_string()])?;
        if !output.status.success() {
            let text = failure_text(&output);
            if is_no_distribution_message(&text)
                || is_no_distribution_message(&decode_wsl_text(&output.stdout))
            {
                return Ok(Vec::new());
            }
            return Err(ProbeError::Failed(text));
        }
        Ok(parse_wsl_list_verbose(&output.stdout))
    }

    fn detect(&self, distribution: &str) -> Result<Vec<FoundInstallation>, ProbeError> {
        let output = run_wsl(&detect_argv(distribution))?;
        if !output.status.success() {
            return Err(ProbeError::Failed(failure_text(&output)));
        }
        if has_no_bash_marker(&output.stdout) {
            return Err(ProbeError::NoShell);
        }
        Ok(parse_probe_output(&String::from_utf8_lossy(&output.stdout)))
    }

    fn probe_folder(&self, distribution: &str, folder: &str) -> Result<FolderProbe, ProbeError> {
        let output = run_wsl(&folder_probe_argv(distribution, folder))?;
        if !output.status.success() {
            return Err(ProbeError::Failed(failure_text(&output)));
        }
        if has_no_bash_marker(&output.stdout) {
            return Err(ProbeError::NoShell);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if text.lines().any(|l| l.trim() == NO_BASHRC_MARKER) {
            return Ok(FolderProbe::NoBashrc);
        }
        parse_probe_output(&text)
            .into_iter()
            .next()
            .map(FolderProbe::Found)
            .ok_or_else(|| {
                ProbeError::Failed(
                    ui_text::tr!("wsl2_bridge.installation.the_folder_check_printed_nothing")
                        .to_string(),
                )
            })
    }
}

/// One distribution and what was found in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DistributionResult {
    pub name: String,
    /// The supported installations found at the standard locations, or why it could not be
    /// looked inside.
    pub installations: Result<Vec<OpenFoamInstallation>, String>,
}

/// Everything one detection pass found (TOR-04-pSBKRkN).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    pub distributions: Vec<DistributionResult>,
}

impl Detection {
    /// Every supported installation found, in distribution order.
    pub fn installations(&self) -> Vec<OpenFoamInstallation> {
        self.distributions
            .iter()
            .filter_map(|d| d.installations.as_ref().ok())
            .flatten()
            .cloned()
            .collect()
    }
}

/// Lists the distributions, then looks inside each (in parallel — each may need booting).
pub fn detect_all(probe: &dyn InstallationProbe) -> Result<Detection, ProbeError> {
    let names = probe.distributions()?;
    let results = std::thread::scope(|scope| {
        let handles: Vec<_> = names
            .iter()
            .map(|name| {
                scope.spawn(move || match probe.detect(name) {
                    // No bash: a utility distribution, not a place for OpenFOAM — not listed.
                    Err(ProbeError::NoShell) => None,
                    result => Some(DistributionResult {
                        name: name.clone(),
                        installations: result
                            .map(|found| found.iter().filter_map(|f| f.supported(name)).collect())
                            .map_err(|e| e.to_string()),
                    }),
                })
            })
            .collect();
        handles
            .into_iter()
            .zip(names.iter())
            .filter_map(|(h, name)| {
                h.join().unwrap_or_else(|_| {
                    Some(DistributionResult {
                        name: name.clone(),
                        installations: Err(ui_text::tr!(
                            "wsl2_bridge.installation.the_check_stopped_unexpectedly"
                        )
                        .to_string()),
                    })
                })
            })
            .collect()
    });
    Ok(Detection {
        distributions: results,
    })
}

/// WSL shows a Linux name's characters that Windows forbids in file names — the control
/// characters and `" * : < > ? \ |` — as U+F000 plus the character (verified on
/// `\\wsl.localhost`). Only those are mapped back; every other character is the name's own.
fn wsl_name_char(c: char) -> char {
    let Some(original) = (c as u32).checked_sub(0xF000).and_then(char::from_u32) else {
        return c;
    };
    let mapped = (0x01..=0x1F).contains(&(original as u32))
        || matches!(original, '"' | '*' | ':' | '<' | '>' | '?' | '\\' | '|');
    if mapped {
        original
    } else {
        c
    }
}

/// Why a folder chosen with "Browse…" is not inside a WSL2 distribution (TOR-04-ADOwizv).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotInWsl;

/// TOR-04-Vu65wfm / TOR-04-ADOwizv: turns the folder the native dialog returned —
/// `\\wsl.localhost\<distribution>\…` (or `\\wsl$\…`, or the `\\?\UNC\…` form) — into the
/// distribution and the Linux path. WSL shows Linux names holding characters Windows forbids
/// (`< > : " | ? *` and `\`) as U+F000 + the character; they are mapped back, so the path is
/// exactly the Linux one. Any other folder is refused.
pub fn wsl_unc_to_distro_path(folder: &std::path::Path) -> Result<(String, String), NotInWsl> {
    let raw = folder.to_string_lossy().replace('/', "\\"); // path-ok: parsed here, never shown
    let rest = if let Some(r) = raw.strip_prefix(r"\\?\UNC\") {
        r.to_string()
    } else if let Some(r) = raw.strip_prefix(r"\\") {
        r.to_string()
    } else {
        return Err(NotInWsl);
    };
    let mut parts = rest.split('\\');
    let host = parts.next().ok_or(NotInWsl)?;
    if !host.eq_ignore_ascii_case("wsl.localhost") && !host.eq_ignore_ascii_case("wsl$") {
        return Err(NotInWsl);
    }
    let distribution = parts.next().filter(|d| !d.is_empty()).ok_or(NotInWsl)?;
    let mut linux = String::new();
    for part in parts.filter(|p| !p.is_empty()) {
        linux.push('/');
        linux.extend(part.chars().map(wsl_name_char));
    }
    if linux.is_empty() {
        linux.push('/');
    }
    Ok((distribution.to_string(), linux))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    /// TOR-04-pSBKRkN: `wsl -l -v` (UTF-16LE, as `wsl.exe` prints it) lists the WSL2
    /// distributions, default marker removed, WSL1 rows skipped.
    #[test]
    fn test_tor_04_psbkrkn_parses_wsl_list_verbose() {
        let out = utf16(
            "  NAME        STATE           VERSION\r\n* Ubuntu      Stopped         2\r\n  \
             OpenFOAM    Stopped         2\r\n  Legacy      Stopped         1\r\n",
        );
        assert_eq!(parse_wsl_list_verbose(&out), ["Ubuntu", "OpenFOAM"]);
        assert!(parse_wsl_list_verbose(&utf16("  NAME STATE VERSION\r\n")).is_empty());
    }

    /// TOR-04-pSBKRkN: the probe's lines give each installation's version and folder; only
    /// v2406 and 11 are supported.
    /// RUN-03: each installation's version and folder are found automatically.
    #[test]
    fn test_tor_04_psbkrkn_parses_probe_lines_and_supported_versions() {
        let found = parse_probe_output(
            "v2406\t/usr/lib/openfoam/openfoam2406\n11\t/opt/openfoam11\nv2312\t/opt/x\nnoise\n",
        );
        assert_eq!(found.len(), 3);
        let supported: Vec<_> = found.iter().filter_map(|f| f.supported("Ubuntu")).collect();
        assert_eq!(
            supported,
            [
                OpenFoamInstallation::new(
                    "Ubuntu",
                    "/usr/lib/openfoam/openfoam2406",
                    OpenFoamVersion::V2406
                ),
                OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11),
            ]
        );
        assert_eq!(
            supported[0].display(),
            "OpenFOAM v2406 at /usr/lib/openfoam/openfoam2406"
        );
        assert_eq!(supported[1].key(), "Ubuntu:11");
        assert_eq!(supported[1].bashrc(), "/opt/openfoam11/etc/bashrc");
    }

    /// TOR-04-FYjFDY2: v2406 solves with `simpleFoam`, OpenFOAM 11 with `foamRun -solver
    /// incompressibleFluid`.
    #[test]
    fn test_tor_04_fyjfdy2_solver_dialect_per_version() {
        assert_eq!(
            OpenFoamVersion::V2406.solver_command().program,
            "simpleFoam"
        );
        assert!(OpenFoamVersion::V2406.solver_command().args.is_empty());
        let v11 = OpenFoamVersion::V11.solver_command();
        assert_eq!(v11.program, "foamRun");
        assert_eq!(v11.args, ["-solver", "incompressibleFluid"]);
    }

    /// TOR-04-jhW5K1V: the probes are fixed scripts; the distribution and folder are their own
    /// argv elements after the script, never inside it.
    #[test]
    fn test_tor_04_jhw5k1v_probe_argv_keeps_paths_out_of_the_script() {
        let hostile = "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/OpenFOAM-11";
        let argv = folder_probe_argv("Ubuntu", hostile);
        assert_eq!(argv[5], SHELL_WRAPPER);
        assert_eq!(argv[7], FOLDER_PROBE_SCRIPT);
        assert!(!SHELL_WRAPPER.contains("orion-injected"));
        assert_eq!(argv.last().unwrap(), hostile);
        assert!(!FOLDER_PROBE_SCRIPT.contains("orion-injected"));
        assert!(FOLDER_PROBE_SCRIPT.starts_with(r#"__sf_d="$1"; set --;"#));
        let argv = detect_argv("Ubuntu; rm -rf ~");
        assert_eq!(argv[1], "Ubuntu; rm -rf ~");
        assert!(!DETECT_SCRIPT.contains("Ubuntu"));
    }

    /// TOR-04-Vu65wfm / TOR-04-ADOwizv: the dialog's `\\wsl.localhost` path gives the
    /// distribution and Linux path; a Windows folder is refused.
    #[test]
    fn test_tor_04_vu65wfm_tor_04_adowizv_maps_wsl_unc_paths() {
        use std::path::Path;
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(
                r"\\wsl.localhost\Ubuntu\home\cfd\OpenFOAM\OpenFOAM-11"
            )),
            Ok((
                "Ubuntu".to_string(),
                "/home/cfd/OpenFOAM/OpenFOAM-11".to_string()
            ))
        );
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(r"\\wsl$\Ubuntu\opt\openfoam11\")),
            Ok(("Ubuntu".to_string(), "/opt/openfoam11".to_string()))
        );
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\opt")),
            Ok(("Ubuntu".to_string(), "/opt".to_string()))
        );
        // WSL shows `>` as U+F03E, `|` as U+F07C (verified on \\wsl.localhost).
        let shown = "\\\\wsl.localhost\\Ubuntu\\tmp\\sf-inj\\OF$(id\u{F03E}\\tmp\\orion-injected)\\OpenFOAM-11";
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(shown)),
            Ok((
                "Ubuntu".to_string(),
                "/tmp/sf-inj/OF$(id>/tmp/orion-injected)/OpenFOAM-11".to_string()
            ))
        );
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(r"C:\OpenFOAM")),
            Err(NotInWsl)
        );
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(r"\\server\share\OpenFOAM")),
            Err(NotInWsl)
        );
        assert_eq!(
            wsl_unc_to_distro_path(Path::new(r"\\wsl.localhost\")),
            Err(NotInWsl)
        );
    }

    /// TOR-04-Vu65wfm: only WSL's own private-use mapping is undone — the Windows-forbidden
    /// characters and control characters; any other private-use character in a name is kept.
    #[test]
    fn test_tor_04_vu65wfm_only_wsl_mapped_characters_are_decoded() {
        for (shown, linux) in [
            ('\u{F03E}', '>'),
            ('\u{F07C}', '|'),
            ('\u{F05C}', '\\'),
            ('\u{F022}', '"'),
            ('\u{F001}', '\u{1}'),
        ] {
            assert_eq!(wsl_name_char(shown), linux);
        }
        for kept in ['\u{F041}', '\u{F07F}', '\u{F02F}', 'a', '\u{F100}'] {
            assert_eq!(wsl_name_char(kept), kept, "{:X}", kept as u32);
        }
    }

    #[test]
    fn test_decode_wsl_text_handles_utf16_and_utf8() {
        assert_eq!(
            decode_wsl_text(&utf16("Failed to attach disk")),
            "Failed to attach disk"
        );
        assert_eq!(decode_wsl_text(b"plain"), "plain");
    }

    #[test]
    fn test_installation_serializes_with_version_labels() {
        let i = OpenFoamInstallation::new("Ubuntu", "/opt/openfoam11", OpenFoamVersion::V11);
        let json = serde_json::to_string(&i).unwrap();
        assert!(json.contains(r#""version":"11""#), "{json}");
        assert_eq!(
            serde_json::from_str::<OpenFoamInstallation>(&json).unwrap(),
            i
        );
    }

    /// PHY-10: each solver family's case runs its own application in v2406 and the matching
    /// `foamRun` module in OpenFOAM 11; no application falls back to the steady solver.
    #[test]
    fn test_phy_10_solver_command_follows_the_case_application() {
        let v = OpenFoamVersion::V2406.solver_command_for(Some("rhoPimpleFoam"));
        assert_eq!((v.program, v.args.len()), ("rhoPimpleFoam", 0));
        let v = OpenFoamVersion::V11.solver_command_for(Some("pimpleFoam"));
        assert_eq!(v.program, "foamRun");
        assert_eq!(v.args, vec!["-solver", "incompressibleFluid"]);
        let v = OpenFoamVersion::V11.solver_command_for(Some("rhoSimpleFoam"));
        assert_eq!(v.args, vec!["-solver", "fluid"]);
        for version in [OpenFoamVersion::V2406, OpenFoamVersion::V11] {
            assert_eq!(version.solver_command_for(None), version.solver_command());
            assert_eq!(
                version.solver_command_for(Some("myOwnFoam")),
                version.solver_command()
            );
        }
    }

    /// VER-01 — Given a case naming icoFoam, interFoam or scalarTransportFoam, When ORION runs
    /// it, Then v2406 starts that solver (not simpleFoam), and OpenFOAM 11 the matching module.
    #[test]
    fn test_ver_01_the_case_solver_is_run_not_the_steady_fallback() {
        for app in [
            "icoFoam",
            "interFoam",
            "buoyantSimpleFoam",
            "buoyantPimpleFoam",
            "reactingFoam",
            "buoyantBoussinesqSimpleFoam",
            "scalarTransportFoam",
        ] {
            let v = OpenFoamVersion::V2406.solver_command_for(Some(app));
            assert_eq!((v.program, v.args.len()), (app, 0));
        }
        let v = OpenFoamVersion::V11.solver_command_for(Some("interFoam"));
        assert_eq!(v.args, vec!["-solver", "incompressibleVoF"]);
    }
}
