//! RUN-15: GPU-accelerated solver options, offered only where they can run. An option is
//! available when two things are both true in the OpenFOAM environment: a GPU answers
//! `nvidia-smi`, and the OpenFOAM installation has a GPU linear-solver library (AmgX, the
//! `libamgx*.so` plug-in of the ESI build). On a machine with no GPU, or an installation without
//! the library, the answer is "none" and no option is shown.
//!
//! `orion gpu-options` prints the answer. The probe runs `nvidia-smi` and `find` as argument
//! lists (no shell), in WSL2 on Windows and directly elsewhere.

use std::process::Command;

/// What the OpenFOAM environment offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuSupport {
    /// The GPU's name, when `nvidia-smi` lists one.
    pub gpu: Option<String>,
    /// The GPU solver library found in the installation.
    pub library: Option<String>,
}

impl GpuSupport {
    /// The two answers (`nvidia-smi --query-gpu=name --format=csv,noheader` output and the
    /// names of the `libamgx*.so` files found) as a support state.
    pub fn from_probe(nvidia_smi: Option<&str>, libraries: &[String]) -> Self {
        let gpu = nvidia_smi
            .and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()))
            .map(str::to_string);
        let library = libraries
            .iter()
            .find(|l| l.starts_with("libamgx") && l.ends_with(".so"))
            .cloned();
        Self { gpu, library }
    }

    /// Whether a GPU solver option is offered.
    pub fn available(&self) -> bool {
        self.gpu.is_some() && self.library.is_some()
    }

    /// One line for the user: the option, or why there is none and what would give one.
    pub fn describe(&self) -> String {
        match (&self.gpu, &self.library) {
            (Some(gpu), Some(lib)) => format!("GPU solver option available: {gpu} with {lib}"),
            (None, _) => {
                "No GPU solver option: no NVIDIA GPU answered nvidia-smi. The solvers run \
                          on the CPU"
                    .to_string()
            }
            (Some(gpu), None) => format!(
                "No GPU solver option: {gpu} is present, but the OpenFOAM installation has no \
                 AmgX library (libamgx*.so). Build OpenFOAM with the AmgX plug-in to enable it"
            ),
        }
    }
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Probes the OpenFOAM environment: inside WSL2 distribution `distribution` when given (the
/// Windows case), directly otherwise. `prefix` is the folder the installation's `platforms`
/// folder lives in (the folder of its `etc/bashrc`).
pub fn detect(distribution: Option<&str>, prefix: &str) -> GpuSupport {
    let wsl = |program: &'static str, args: &[&str]| -> Option<String> {
        match distribution {
            Some(d) => {
                let mut all = vec!["-d", d, "-e", program];
                all.extend_from_slice(args);
                run("wsl.exe", &all)
            }
            None => run(program, args),
        }
    };
    let smi = wsl("nvidia-smi", &["--query-gpu=name", "--format=csv,noheader"]);
    let found = wsl(
        "find",
        &[prefix, "-name", "libamgx*.so", "-printf", "%f\\n"],
    )
    .unwrap_or_default();
    let libraries: Vec<String> = found.lines().map(str::to_string).collect();
    GpuSupport::from_probe(smi.as_deref(), &libraries)
}

/// `orion gpu-options`: see `Command::GpuOptions`.
pub fn cli(distribution: Option<&str>, prefix: &str) -> i32 {
    let support = detect(distribution, prefix);
    println!("{}", support.describe());
    println!(
        "gpu-options: {}",
        if support.available() {
            "available"
        } else {
            "none"
        }
    );
    crate::cli::EXIT_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RUN-15: with no GPU answering, or no library, no option is offered, and the line says what
    /// is missing.
    #[test]
    fn test_run_15_no_option_without_a_gpu_or_a_library() {
        let none = GpuSupport::from_probe(None, &[]);
        assert!(!none.available());
        assert!(
            none.describe().contains("no NVIDIA GPU"),
            "{}",
            none.describe()
        );
        let gpu_only = GpuSupport::from_probe(Some("NVIDIA RTX A4000\n"), &["libfoo.so".into()]);
        assert!(!gpu_only.available());
        assert!(
            gpu_only.describe().contains("AmgX"),
            "{}",
            gpu_only.describe()
        );
        let lib_only = GpuSupport::from_probe(Some("\n"), &["libamgxSolvers.so".into()]);
        assert!(!lib_only.available());
    }

    /// RUN-15: a GPU and the library together offer the option.
    #[test]
    fn test_run_15_option_with_a_gpu_and_the_library() {
        let both = GpuSupport::from_probe(
            Some("NVIDIA RTX A4000\n"),
            &["libother.so".into(), "libamgxSolvers.so".into()],
        );
        assert!(both.available());
        assert!(both.describe().contains("RTX A4000"), "{}", both.describe());
    }

    /// RUN-15.1: on this CPU-only machine the real probe offers nothing.
    #[test]
    fn test_run_15_1_the_real_probe_on_a_cpu_only_machine_offers_nothing() {
        if run("nvidia-smi", &["-L"]).is_some() {
            return; // A GPU machine: nothing to prove here.
        }
        assert!(!detect(None, "/nonexistent-openfoam").available());
    }
}
