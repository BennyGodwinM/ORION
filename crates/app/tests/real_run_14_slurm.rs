//! RUN-14 and INT-15 against a real Slurm cluster and the real solver (OpenFOAM v2406
//! `simpleFoam`, the pitzDaily tutorial, 300 iterations): `cluster-run` copies the case to the
//! cluster folder over `scp`, submits the job with `sbatch` over `ssh`, follows the solver log
//! while the job runs (one `residual` line per iteration, spread over the run, not one dump at
//! the end), and copies the case back. The copied-back case has the same files as the cluster's, each with the same SHA-256
//! (INT-15.1), and the result equals a local serial run of the same case.
//!
//! Opt-in (`#[ignore]`): needs `sbatch`, key-based `ssh` to `ORION_REAL_SLURM_HOST` (a test
//! cluster; `localhost` on a one-node Slurm in a container) and
//! `ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc` (the same path on the
//! cluster): `ORION_REAL_SLURM_HOST=localhost cargo test -p app --test real_run_14_slurm --
//! --ignored --nocapture`.

mod real_common;

use real_common::{copy_dir, foam, foam_logged, scratch};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn set(text: &str, key: &str, value: &str) -> String {
    text.lines()
        .map(|l| {
            if l.starts_with(key) && l[key.len()..].starts_with(char::is_whitespace) {
                format!("{key:<16}{value};")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// SHA-256 of every file under `dir`, by path. Comparing two of these maps finds a file that
/// is missing, extra or different, in either direction. A link would not be a plain file and
/// fails the comparison rather than being skipped.
fn checksums(dir: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            let p = e.path();
            if e.file_type().unwrap().is_dir() {
                walk(&p, base, out);
            } else {
                assert!(e.file_type().unwrap().is_file(), "not a plain file");
                let sum = Sha256::digest(std::fs::read(&p).unwrap());
                let name = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                out.insert(name, format!("{sum:x}"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// pitzDaily with its mesh made, 300 iterations allowed, in `work/pitzDaily`.
fn pitz_daily(work: &Path, bashrc: &str) -> PathBuf {
    let tutorial = Path::new(bashrc)
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("tutorials/incompressible/simpleFoam/pitzDaily");
    let local = work.join("pitzDaily");
    copy_dir(&tutorial, &local);
    let cd = std::fs::read_to_string(local.join("system/controlDict")).unwrap();
    let cd = set(&set(&cd, "endTime", "300"), "writeInterval", "300");
    std::fs::write(local.join("system/controlDict"), cd).unwrap();
    foam_logged(&local, "blockMesh");
    local
}

fn spec(ranks: u32, bashrc: &str) -> run_control::cluster::JobSpec {
    run_control::cluster::JobSpec {
        name: "pitzDaily".into(),
        ranks,
        nodes: 1,
        wall_time: "00:10:00".into(),
        queue: None,
        account: None,
        solver: String::new(),
        bashrc: bashrc.to_string(),
    }
}

#[test]
#[ignore = "needs a Slurm test cluster over ssh and OpenFOAM v2406 (see the file comment)"]
fn real_run_14_case_runs_on_slurm_with_live_residuals_and_comes_back_equal() {
    let host = std::env::var("ORION_REAL_SLURM_HOST")
        .expect("set ORION_REAL_SLURM_HOST to the test cluster's host (localhost for one node)");
    let bashrc = real_common::bashrc();
    let work = scratch("run14");
    let local = pitz_daily(&work, &bashrc);
    let reference = work.join("reference");
    copy_dir(&local, &reference);
    let (code, _) = foam(&reference, "simpleFoam", &[]);
    assert_eq!(code, 0, "the local reference run failed");

    let cluster_dir = work.join("cluster");
    std::fs::create_dir_all(&cluster_dir).unwrap();
    let to = format!("{host}:{}", cluster_dir.display());
    let settings = app::cluster_cli::run_settings(&local, "slurm", spec(1, &bashrc), None, 1);
    assert_eq!(settings.spec.solver, "simpleFoam", "read from controlDict");
    let times = RefCell::new(Vec::<Instant>::new());
    let progress = RefCell::new(Vec::<String>::new());
    let result = app::cluster_cli::run(
        &local,
        &to,
        &settings,
        &run_control::cluster_run::SshTransport,
        None,
        &mut |line| {
            assert!(line.starts_with("residual iteration="), "{line}");
            times.borrow_mut().push(Instant::now());
        },
        &mut |line| progress.borrow_mut().push(line.to_string()),
    );
    let text = result.unwrap_or_else(|(_, e)| panic!("cluster-run failed: {e}"));
    assert!(text.contains("finished"), "{text}");
    println!("{}", progress.borrow().join("\n"));

    // Live residuals: every iteration came back, spread over the run.
    let times = times.borrow();
    // pitzDaily meets its residual targets at iteration 281, before the 300 it is allowed.
    let mirrored = std::fs::read_to_string(local.join("log.simpleFoam")).unwrap();
    let steps = mirrored
        .lines()
        .filter(|l| l.starts_with("Time = "))
        .count();
    assert!(steps >= 200, "{steps} iterations");
    assert_eq!(times.len(), steps, "one residual line per iteration");
    let spread = times.last().unwrap().duration_since(times[0]);
    assert!(
        spread.as_secs_f64() > 1.0,
        "the residuals came as one block ({spread:?}), not while the job ran"
    );
    assert!(progress.borrow().iter().any(|l| l.contains("Running")));

    // INT-15.1: the copied-back case equals the cluster's files.
    let remote = cluster_dir.join("pitzDaily");
    let sums = checksums(&remote);
    let last = steps.to_string();
    assert!(sums.contains_key(&format!("{last}/p")), "{sums:?}");
    println!(
        "serial: {} files on the cluster, SHA-256 compared",
        sums.len()
    );
    assert_eq!(sums, checksums(&local));
    // The same answer as the local serial run.
    for f in [format!("{last}/p"), format!("{last}/U")] {
        assert_eq!(
            std::fs::read(reference.join(&f)).unwrap(),
            std::fs::read(local.join(&f)).unwrap(),
            "{f} differs from the local run"
        );
    }
    // The mirrored log is the solver's own.
    assert!(mirrored.contains("End"));
}

/// INT-15.1 for a parallel job: the folder on the cluster does not exist yet and is named from
/// the home folder (`~/`), the job removes files that were sent (`decomposePar -force` drops an
/// old run's `processor7`), and the case still comes back equal to the cluster's, file for file.
#[test]
#[ignore = "needs a Slurm test cluster over ssh and OpenFOAM v2406 (see the file comment)"]
fn real_int_15_parallel_case_comes_back_equal_to_the_cluster() {
    let host = std::env::var("ORION_REAL_SLURM_HOST")
        .expect("set ORION_REAL_SLURM_HOST to the test cluster's host (localhost for one node)");
    let bashrc = real_common::bashrc();
    let work = scratch("int15");
    let local = pitz_daily(&work, &bashrc);
    std::fs::write(
        local.join("system/decomposeParDict"),
        "FoamFile { version 2.0; format ascii; class dictionary; object decomposeParDict; }\n\
         numberOfSubdomains 4;\nmethod scotch;\n",
    )
    .unwrap();
    // Left by an earlier run with more ranks.
    std::fs::create_dir_all(local.join("processor7/0")).unwrap();
    std::fs::write(local.join("processor7/0/p"), "old\n").unwrap();

    // The test cluster shares this machine's home folder.
    let name = format!("orion-int15-{}", std::process::id());
    let in_home = PathBuf::from(std::env::var("HOME").unwrap()).join(&name);
    let _ = std::fs::remove_dir_all(&in_home);
    let to = format!("{host}:~/{name}/runs");
    let settings = app::cluster_cli::run_settings(&local, "slurm", spec(4, &bashrc), None, 1);
    let progress = RefCell::new(Vec::<String>::new());
    let result = app::cluster_cli::run(
        &local,
        &to,
        &settings,
        &run_control::cluster_run::SshTransport,
        None,
        &mut |_| {},
        &mut |line| progress.borrow_mut().push(line.to_string()),
    );
    println!("{}", progress.borrow().join("\n"));
    result.unwrap_or_else(|(_, e)| panic!("cluster-run failed: {e}"));

    let remote = in_home.join("runs/pitzDaily");
    let sums = checksums(&remote);
    for rank in 0..4 {
        assert!(
            sums.keys()
                .any(|n| n.starts_with(&format!("processor{rank}/"))),
            "no processor{rank} on the cluster"
        );
    }
    println!(
        "parallel: {} files on the cluster, SHA-256 compared",
        sums.len()
    );
    assert_eq!(sums, checksums(&local));
    // What the job removed is kept beside the case.
    let aside = std::fs::read_dir(&work)
        .unwrap()
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("pitzDaily.removed-by-job-")
        })
        .expect("no folder of removed files");
    assert_eq!(
        std::fs::read_to_string(aside.path().join("processor7/0/p")).unwrap(),
        "old\n"
    );
    let _ = std::fs::remove_dir_all(&in_home);
}
