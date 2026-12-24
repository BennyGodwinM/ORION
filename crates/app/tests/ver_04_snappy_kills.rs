//! VER-04: `snappyHexMesh` killed at random times while ORION's own mesh step
//! (`meshing::runner::run_mesh_sequence`: clear the old mesh, blockMesh, snappyHexMesh serial
//! or decomposed on 2 cores, checkMesh with the quality gate) runs a sphere-in-a-box case ORION
//! wrote, on real OpenFOAM v2406. After each kill the step must not report a good mesh, the
//! project file must be untouched and open with ORION's loader, and running the same step again
//! on the same folder must give a mesh that passes the quality gate and `checkMesh` ("Mesh OK").
//!
//! The mesh step translates a Windows case path for WSL2, so on this Linux host the case is
//! given as the relative folder `C:/…` and `NativeBackend` maps `/mnt/c/…` back to it and runs
//! the real programs directly.
//!
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc cargo test -p app --test
//! ver_04_snappy_kills -- --ignored --nocapture`; `ORION_VER04_SNAPPY_TRIALS` (default 40).
#![cfg(target_os = "linux")]

mod real_common;

use app::project_state::ProjectState;
use geometry::domain::DomainBox;
use geometry::mesh::TriangleMesh;
use geometry::patch::{Patch, PatchSet};
use meshing::case_writer::{write_case, LengthUnit, MeshSettings, PatchLevels};
use meshing::runner::{run_mesh_sequence, MeshStage};
use project_store::autosave::{load_stamped, save_stamped};
use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wsl2_bridge::{Backend, BackendError, OpenFoamInstallation, OpenFoamVersion};

/// Runs the programs the mesh step asks for as plain Linux processes, each in a session of its
/// own, and (when asked) kills the snappyHexMesh session after a delay.
struct NativeBackend {
    child: Option<Child>,
    output: Arc<Mutex<Vec<String>>>,
    kill_snappy_after: Option<Duration>,
    killed: bool,
    snappy_started: Option<Instant>,
    snappy_took: Option<Duration>,
}

impl NativeBackend {
    fn new(kill_snappy_after: Option<Duration>) -> Self {
        NativeBackend {
            child: None,
            output: Arc::default(),
            kill_snappy_after,
            killed: false,
            snappy_started: None,
            snappy_took: None,
        }
    }
}

/// SIGKILL for every process of the session led by `pid` (mpirun's ranks included).
fn kill_session(pid: u32) {
    let _ = Command::new("pkill")
        .args(["-9", "-s", &pid.to_string()])
        .status();
}

impl Backend for NativeBackend {
    fn start(&mut self, _: &str, program: &str, args: &[String]) -> Result<(), BackendError> {
        let args: Vec<String> = args.iter().map(|a| a.replace("/mnt/c/", "C:/")).collect();
        // `setsid -w`: a new session (so a kill takes mpirun's ranks too), and the exit code.
        let mut child = Command::new("setsid")
            .args(["-w", "bash", "-c"])
            .arg(r#"b=$1; shift; load() { source "$b"; }; load >/dev/null 2>&1; exec "$@" 2>&1"#)
            .arg("_")
            .arg(real_common::bashrc())
            .arg(program)
            .args(args)
            .env("OMPI_ALLOW_RUN_AS_ROOT", "1")
            .env("OMPI_ALLOW_RUN_AS_ROOT_CONFIRM", "1")
            .env("OMPI_MCA_rmaps_base_oversubscribe", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| BackendError::ProcessError(e.to_string()))?;
        let out = child.stdout.take().expect("piped");
        let sink = self.output.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
                sink.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&line).into_owned());
            }
        });
        if program == "snappyHexMesh" || program == "mpirun" {
            self.snappy_started = Some(Instant::now());
            if let Some(after) = self.kill_snappy_after {
                let pid = child.id();
                std::thread::spawn(move || {
                    std::thread::sleep(after);
                    // The child is not a group leader, so `setsid` runs the program in the
                    // child's own process and `pid` leads the session.
                    kill_session(pid);
                });
            }
        }
        self.child = Some(child);
        Ok(())
    }

    fn poll_output(&mut self) -> Vec<String> {
        std::mem::take(&mut self.output.lock().unwrap())
    }

    fn try_wait(&mut self) -> Option<Result<i32, BackendError>> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                // Whether the kill landed is what the process says: a kill sent after it had
                // ended changes nothing and does not count.
                if status.signal() == Some(9) {
                    self.killed = true;
                }
                if let Some(started) = self.snappy_started.take() {
                    self.snappy_took = Some(started.elapsed());
                }
                Some(Ok(status.code().unwrap_or(-1)))
            }
            Ok(None) => None,
            Err(e) => Some(Err(BackendError::ProcessError(e.to_string()))),
        }
    }

    fn cancel(&mut self) -> Result<(), BackendError> {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
        }
        Ok(())
    }
}

/// A sphere of radius 0.5 m, `n` × 2`n` quads.
fn sphere(n: u32) -> TriangleMesh {
    let mut vertices = Vec::new();
    for i in 0..=n {
        let t = std::f32::consts::PI * i as f32 / n as f32;
        for j in 0..2 * n {
            let p = std::f32::consts::PI * j as f32 / n as f32;
            vertices.push([
                0.5 * t.sin() * p.cos(),
                0.5 * t.sin() * p.sin(),
                0.5 * t.cos(),
            ]);
        }
    }
    let at = |i: u32, j: u32| i * 2 * n + j % (2 * n);
    let mut triangles = Vec::new();
    for i in 0..n {
        for j in 0..2 * n {
            if i > 0 {
                triangles.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
            if i + 1 < n {
                triangles.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            }
        }
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

fn write_sphere_case(case: &Path) {
    let mesh = sphere(24);
    let patches = PatchSet {
        patches: vec![Patch {
            name: "ball".to_string(),
            face_indices: (0..mesh.triangles.len() as u32).collect(),
            kind: Default::default(),
        }],
    };
    let domain = DomainBox {
        upstream_chords: 2.0,
        downstream_chords: 4.0,
        ..DomainBox::default()
    };
    let settings = MeshSettings {
        base_cell_size: Some(0.2),
        surface_levels: vec![PatchLevels {
            patch: "ball".to_string(),
            min: 3,
            max: 3,
            derived: false,
        }],
        ..MeshSettings::default()
    };
    write_case(
        case,
        &mesh,
        LengthUnit::Metre,
        &domain,
        &[],
        &patches,
        [-1.3, 0.11, 0.07],
        &settings,
    )
    .unwrap();
}

/// A deterministic pseudo-random number in 0..1 for trial `i`.
fn unit(i: u64) -> f64 {
    let mut x = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x % 1_000_003) as f64 / 1_000_003.0
}

#[test]
#[ignore = "needs OpenFOAM v2406: set ORION_OPENFOAM_BASHRC (see the file comment)"]
fn test_ver_04_snappy_kills_are_always_recoverable_by_meshing_again() {
    let trials: u64 = std::env::var("ORION_VER04_SNAPPY_TRIALS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40);
    let work = real_common::scratch("ver04-snappy");
    std::env::set_current_dir(&work).unwrap();
    std::fs::create_dir_all("C:").unwrap();
    let installation = OpenFoamInstallation::new(
        "Ubuntu",
        "/usr/lib/openfoam/openfoam2406",
        OpenFoamVersion::V2406,
    );
    let never = AtomicBool::new(false);
    let base = PathBuf::from("C:/base");
    write_sphere_case(&base);

    // How long snappyHexMesh takes here, serial and on 2 cores.
    let took: Vec<Duration> = [1u32, 2]
        .iter()
        .map(|&cores| {
            let case = PathBuf::from(format!("C:/measure{cores}"));
            real_common::copy_dir(&base, &case);
            let mut backend = NativeBackend::new(None);
            let out = run_mesh_sequence(&mut backend, &installation, &case, cores, &never);
            assert!(
                out.passes_quality_gate(),
                "{cores} core(s): {}",
                real_common::tail(&out.log_text)
            );
            backend.snappy_took.expect("snappyHexMesh ran")
        })
        .collect();

    let (mut kills, mut partial, mut finished_first) = (0u64, 0u64, 0u64);
    let mut trial = 0u64;
    let mut per_cores = [0u64; 2];
    while kills < trials {
        let which = (trial % 2) as usize;
        let cores = which as u32 + 1;
        let case = PathBuf::from(format!("C:/t{trial}"));
        real_common::copy_dir(&base, &case);
        let project_file = work.join(format!("t{trial}.orion.json"));
        save_stamped(&project_file, &ProjectState::default(), trial + 1).unwrap();
        let project = std::fs::read(&project_file).unwrap();

        let after = took[which].mul_f64(0.02 + 0.98 * unit(trial + 500));
        let mut backend = NativeBackend::new(Some(after));
        let outcome = run_mesh_sequence(&mut backend, &installation, &case, cores, &never);
        if !backend.killed {
            // snappyHexMesh ended before the kill: not a stop trial.
            finished_first += 1;
            trial += 1;
            assert!(finished_first <= trials, "the kills keep missing");
            continue;
        }
        kills += 1;
        per_cores[which] += 1;
        assert!(
            !outcome.passes_quality_gate()
                && outcome.stage_failed == Some(MeshStage::SnappyHexMesh),
            "trial {trial}: a killed mesh run was reported as {:?}",
            outcome.stage_failed
        );
        assert_eq!(
            std::fs::read(&project_file).unwrap(),
            project,
            "trial {trial}"
        );
        load_stamped::<ProjectState>(&project_file).unwrap();
        let (code, log) = real_common::foam(&case, "checkMesh", &[]);
        if code != 0 || !log.contains("Mesh OK") {
            partial += 1;
        }

        // The same mesh step again, on the folder as the kill left it.
        let mut backend = NativeBackend::new(None);
        let again = run_mesh_sequence(&mut backend, &installation, &case, cores, &never);
        assert!(
            again.passes_quality_gate(),
            "trial {trial}: the re-run failed:\n{}",
            real_common::tail(&again.log_text)
        );
        let (code, log) = real_common::foam(&case, "checkMesh", &[]);
        assert_eq!(code, 0, "trial {trial}:\n{}", real_common::tail(&log));
        assert!(
            log.contains("Mesh OK"),
            "trial {trial}:\n{}",
            real_common::tail(&log)
        );
        let _ = std::fs::remove_dir_all(&case);
        trial += 1;
    }
    eprintln!(
        "VER-04 snappy: {kills} kills ({} serial, {} on 2 cores; snappyHexMesh takes {took:?}), \
         {partial} left a mesh checkMesh refused, every re-run passed the quality gate and gave \
         Mesh OK; {finished_first} runs ended before the kill (not counted)",
        per_cores[0], per_cores[1]
    );
    std::env::set_current_dir(std::env::temp_dir()).unwrap();
    let _ = std::fs::remove_dir_all(&work);
}
