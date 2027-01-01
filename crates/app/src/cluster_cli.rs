//! INT-15: `orion cluster-job`, `cluster-push`, `cluster-pull` and `cluster-submit`. The
//! scripts and argument lists are made by `run_control::cluster`; this runs `scp` and `ssh`
//! as separate arguments (no shell) and reports what happened.

use crate::network_policy::Policy;
use run_control::cluster::{self, JobSpec, Scheduler, Target};
use std::path::{Path, PathBuf};
use std::process::Command;

/// `Err((true, ..))` is an invalid invocation (exit 2), `Err((false, ..))` an operational one.
pub type Failure = (bool, String);

fn scheduler(name: &str) -> Result<Scheduler, Failure> {
    Scheduler::parse(name).ok_or((
        true,
        format!("'{name}' is not a scheduler. Use slurm or pbs."),
    ))
}

fn target(text: &str) -> Result<Target, Failure> {
    Target::parse(text).map_err(|e| (true, e))
}

/// INT-24: the network policy in `app_dir` (the settings folder) decides whether `host` may be
/// used, and the decision goes to the access log. A command with no host (a local folder) is
/// not network use.
fn gate(app_dir: Option<&Path>, event: &str, target: &Target) -> Result<(), Failure> {
    let Some(host) = &target.host else {
        return Ok(());
    };
    let policy = app_dir.map_or_else(Policy::open, Policy::load);
    let verdict = policy.check_host(host);
    if let Some(dir) = app_dir {
        let name = host.rsplit('@').next().unwrap_or(host);
        let outcome = if verdict.is_ok() {
            "allowed"
        } else {
            "refused"
        };
        crate::access_log::record(dir, outcome, event, &format!("host={name}"));
    }
    verdict.map_err(|e| (false, e))
}

fn run_tool(program: &str, args: &[std::ffi::OsString]) -> Result<(), Failure> {
    let out = Command::new(program).args(args).output().map_err(|e| {
        (
            false,
            format!("{program} could not start ({e}). Install it, or add it to the PATH."),
        )
    })?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let first = text.lines().next().unwrap_or("no message");
    Err((
        false,
        format!(
            "{program} failed: {first}. Check the host name, your key and the folder, then try again."
        ),
    ))
}

/// Writes the job script into `case` (as `job.slurm` or `job.pbs`).
#[allow(clippy::too_many_arguments)]
pub fn job(case: &Path, sched: &str, spec: &JobSpec) -> Result<String, Failure> {
    let sched = scheduler(sched)?;
    let text = cluster::script(sched, spec).map_err(|e| (true, e))?;
    if !case.join("system").is_dir() {
        return Err((
            false,
            "The folder is not an OpenFOAM case (it has no system folder). Give the case folder."
                .into(),
        ));
    }
    let path = case.join(sched.script_name());
    project_store::atomic_write::atomic_write(&path, text.as_bytes()).map_err(|e| {
        (
            false,
            format!(
                "Could not write {} ({e}). Check that you can write to the case.",
                sched.script_name()
            ),
        )
    })?;
    Ok(format!(
        "cluster-job: wrote {} for {} rank(s) over {} node(s); submit with {} {}",
        sched.script_name(),
        spec.ranks,
        spec.nodes,
        sched.submit_command(),
        sched.script_name()
    ))
}

/// Copies the case folder into `to`.
pub fn push(case: &Path, to: &str, app_dir: Option<&Path>) -> Result<String, Failure> {
    let to = target(to)?;
    gate(app_dir, "cluster-push", &to)?;
    if !case.join("system").is_dir() {
        return Err((
            false,
            "The folder is not an OpenFOAM case (it has no system folder). Give the case folder."
                .into(),
        ));
    }
    if let Some(args) = cluster::make_dir_args(&to) {
        let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
        run_tool("ssh", &args)?;
    }
    run_tool("scp", &cluster::push_args(case, &to))?;
    Ok(format!(
        "cluster-push: copied {} to {}",
        case.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        to.scp_text()
    ))
}

/// Copies the remote case folder `from` into the local folder `into`.
pub fn pull(from: &str, into: &Path, app_dir: Option<&Path>) -> Result<String, Failure> {
    let from = target(from)?;
    gate(app_dir, "cluster-pull", &from)?;
    if !into.is_dir() {
        return Err((
            false,
            "The local folder does not exist. Make it, or give an existing folder.".into(),
        ));
    }
    run_tool("scp", &cluster::pull_args(&from, into))?;
    Ok(format!("cluster-pull: copied {} back", from.scp_text()))
}

/// Submits the job script in the remote case folder.
pub fn submit(case_dir: &str, sched: &str, app_dir: Option<&Path>) -> Result<String, Failure> {
    let sched = scheduler(sched)?;
    let t = target(case_dir)?;
    gate(app_dir, "cluster-submit", &t)?;
    let args = cluster::submit_args(sched, &t).map_err(|e| (true, e))?;
    let os: Vec<std::ffi::OsString> = args.iter().map(std::ffi::OsString::from).collect();
    let out = Command::new("ssh").args(&os).output().map_err(|e| {
        (
            false,
            format!("ssh could not start ({e}). Install it, or add it to the PATH."),
        )
    })?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        return Err((
            false,
            format!(
                "The submit failed: {}. Check that the job script is in the folder and the scheduler is on the host.",
                text.lines().next().unwrap_or("no message")
            ),
        ));
    }
    Ok(format!(
        "cluster-submit: {}",
        String::from_utf8_lossy(&out.stdout).trim()
    ))
}

/// The solver the case names (`application` in system/controlDict).
fn case_application(case: &Path) -> Option<String> {
    let text = std::fs::read_to_string(case.join("system/controlDict")).ok()?;
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("application")?;
        let word = rest.trim().trim_end_matches(';').trim();
        (!word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
            .then(|| word.to_string())
    })
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The files under `dir`, relative to it. Links are not followed or listed, so nothing outside
/// the folder is ever named.
fn files_in(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files_in(dir, &path, out)?;
        } else if kind.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// INT-15.1: the job may remove files (old `processor*` folders, purged time folders). Files
/// that were sent and are not in the copy from the cluster are moved out of the case into
/// `aside`, so the case equals the cluster's and nothing is deleted. Returns how many moved.
fn set_aside(case: &Path, pulled: &Path, sent: &[PathBuf], aside: &Path) -> std::io::Result<usize> {
    let mut moved = 0;
    for rel in sent {
        if pulled.join(rel).exists() || !case.join(rel).is_file() {
            continue;
        }
        let to = aside.join(rel);
        std::fs::create_dir_all(to.parent().unwrap_or(aside))?;
        std::fs::rename(case.join(rel), to)?;
        moved += 1;
        // Folders that are now empty and not on the cluster go too.
        for dir in rel.ancestors().skip(1) {
            if dir.as_os_str().is_empty()
                || pulled.join(dir).exists()
                || std::fs::remove_dir(case.join(dir)).is_err()
            {
                break;
            }
        }
    }
    Ok(moved)
}

/// A folder beside the case that is not there yet.
fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let mut path = parent.join(name);
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = parent.join(format!("{name}-{n}"));
    }
    path
}

/// What a remote run needs besides the case and the place.
#[derive(Debug)]
pub struct RunSettings {
    pub scheduler: String,
    pub spec: JobSpec,
    /// Seconds between looks at the cluster.
    pub poll_seconds: u64,
    /// RUN-14: set to ask the scheduler to cancel the job; the run then follows the job to its
    /// end and copies the case back as usual.
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

/// RUN-14: sends the case to the cluster, submits it, follows the job and the solver log until
/// the job ends (`out` gets one line per new residual sample, `info` the progress), then copies
/// the case back over the local folder. The solver log is mirrored to the case's own
/// `log.<solver>`, so the Run screen's readers see it as they see a local run's.
pub fn run(
    case: &Path,
    to: &str,
    settings: &RunSettings,
    transport: &dyn run_control::cluster_run::Transport,
    app_dir: Option<&Path>,
    out: &mut dyn FnMut(&str),
    info: &mut dyn FnMut(&str),
) -> Result<String, Failure> {
    use run_control::cluster_run::{self as cr, Follower, JobState, RemoteRun};
    let sched = scheduler(&settings.scheduler)?;
    let to_t = target(to)?;
    gate(app_dir, "cluster-run", &to_t)?;
    let case_name = case
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or((true, "Give the case folder, not a drive root.".to_string()))?;
    let remote = cr::remote_case(&to_t, &case_name).map_err(|e| (true, e))?;
    let host = remote.host.clone().unwrap_or_default();
    job(case, &settings.scheduler, &settings.spec)?;
    let mut sent = Vec::new();
    files_in(case, Path::new(""), &mut sent)
        .map_err(|e| (false, format!("Could not list the case's files ({e}).")))?;
    push(case, to, None)?;
    info(&format!("sent {case_name} to {}", to_t.scp_text()));
    let submit_args = cluster::submit_args(sched, &remote).map_err(|e| (true, e))?;
    let answer = transport
        .ssh(&submit_args)
        .map_err(|e| (false, format!("The submit failed: {e}")))?;
    let job_id = cr::parse_job_id(sched, &answer).ok_or((
        false,
        "The scheduler did not give a job id. Check that the job script is valid on the host."
            .to_string(),
    ))?;
    info(&format!("submitted job {job_id}"));
    let log_name = format!("log.{}", settings.spec.solver);
    let mut follower = Follower::new(RemoteRun {
        scheduler: sched,
        host: host.clone(),
        dir: remote.dir.clone(),
        job_id: job_id.clone(),
        log_name: log_name.clone(),
    });
    let local_log = case.join(&log_name);
    std::fs::write(&local_log, b"").map_err(|e| {
        (
            false,
            format!("Could not write {log_name} ({e}). Check that you can write to the case."),
        )
    })?;
    let mut log_file = std::fs::OpenOptions::new()
        .append(true)
        .open(&local_log)
        .map_err(|e| (false, format!("Could not write {log_name} ({e}).")))?;
    let mut accumulator = run_control::residual::ResidualAccumulator::default();
    let mut last_state = None;
    let mut cancel_sent = false;
    let final_state = loop {
        if !cancel_sent
            && settings
                .cancel
                .as_ref()
                .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
        {
            cancel_sent = true;
            match cr::cancel_args(follower.run()).map(|args| transport.ssh(&args)) {
                Ok(Ok(_)) => info(&format!("asked the scheduler to cancel job {job_id}")),
                Ok(Err(e)) | Err(e) => info(&format!("could not cancel job {job_id}: {e}")),
            }
        }
        let poll = follower
            .poll(transport)
            .map_err(|e| (false, format!("Lost the cluster: {e}")))?;
        if !poll.new_log.is_empty() {
            use std::io::Write;
            let _ = log_file.write_all(poll.new_log.as_bytes());
            let lines: Vec<String> = poll.new_log.lines().map(str::to_string).collect();
            for sample in accumulator.feed(&lines) {
                let mut line = format!("residual iteration={}", sample.iteration);
                for (field, v) in &sample.fields {
                    line.push_str(&format!(" {field}={v:e}"));
                }
                out(&line);
            }
        }
        if last_state.as_ref() != Some(&poll.state) {
            info(&format!("job {job_id} is {:?}", poll.state));
            last_state = Some(poll.state.clone());
        }
        if poll.state.is_finished() {
            break poll.state;
        }
        std::thread::sleep(std::time::Duration::from_secs(settings.poll_seconds.max(1)));
    };
    if let Some(sample) = accumulator.finish() {
        let mut line = format!("residual iteration={}", sample.iteration);
        for (field, v) in &sample.fields {
            line.push_str(&format!(" {field}={v:e}"));
        }
        out(&line);
    }
    // Bring the case back, over the local one.
    let parent = case.parent().unwrap_or(Path::new("."));
    let scratch = parent.join(format!(".orion-cluster-pull-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| {
        (
            false,
            format!(
                "Could not make a folder beside the case ({e}). Check that you can write there."
            ),
        )
    })?;
    let pulled = run_tool("scp", &cluster::pull_args(&remote, &scratch)).and_then(|()| {
        let pulled = scratch.join(&case_name);
        let failed = |e| {
            (
                false,
                format!("Could not copy the results into the case ({e})."),
            )
        };
        let aside = free_folder(parent, &format!("{case_name}.removed-by-job-{job_id}"));
        let moved = set_aside(case, &pulled, &sent, &aside).map_err(failed)?;
        if moved > 0 {
            info(&format!(
                "{moved} file(s) that the job removed on the cluster were moved to the folder {} beside the case",
                aside.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        copy_tree(&pulled, case).map_err(failed)
    });
    let _ = std::fs::remove_dir_all(&scratch);
    pulled?;
    match final_state {
        JobState::Completed | JobState::Gone => Ok(format!(
            "cluster-run: job {job_id} finished and the case is back in the local folder"
        )),
        other => Err((
            false,
            format!(
                "The cluster job ended as {other:?}. The case and log are copied back; read {log_name} for the cause."
            ),
        )),
    }
}

/// Builds the settings of `cluster-run` from the command line values; the solver is the case's
/// `application` when none is given.
pub fn run_settings(
    case: &Path,
    scheduler: &str,
    mut spec: JobSpec,
    solver: Option<String>,
    poll_seconds: u64,
) -> RunSettings {
    if let Some(s) = solver.or_else(|| case_application(case)) {
        spec.solver = s;
    }
    RunSettings {
        scheduler: scheduler.to_string(),
        spec,
        poll_seconds,
        cancel: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> JobSpec {
        JobSpec {
            name: "c1".into(),
            ranks: 4,
            nodes: 1,
            wall_time: "01:00:00".into(),
            queue: None,
            account: None,
            solver: "icoFoam".into(),
            bashrc: "/opt/of/etc/bashrc".into(),
        }
    }

    /// The copy to the "cluster" (a folder on this machine: `scp` copies between local paths
    /// the same way) and back gives files equal to the originals, byte for byte.
    #[test]
    #[cfg_attr(windows, ignore = "scp reads C: as a host")]
    fn test_int_15_copy_out_and_back_gives_equal_files() {
        if Command::new("scp").arg("-V").output().is_err() {
            return;
        }
        let root = std::env::temp_dir().join(format!("orion-int15-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let case = root.join("local/cavity");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::create_dir_all(case.join("0.5")).unwrap();
        std::fs::write(case.join("system/controlDict"), "application icoFoam;\n").unwrap();
        std::fs::write(case.join("0.5/U"), "(1 2 3)\n".repeat(1000)).unwrap();
        job(&case, "slurm", &spec()).unwrap();
        let cluster_dir = root.join("cluster");
        std::fs::create_dir_all(&cluster_dir).unwrap();
        push(&case, cluster_dir.to_str().unwrap(), None).unwrap();
        let remote = cluster_dir.join("cavity");
        for f in ["system/controlDict", "0.5/U", "job.slurm"] {
            assert_eq!(
                std::fs::read(case.join(f)).unwrap(),
                std::fs::read(remote.join(f)).unwrap(),
                "{f}"
            );
        }
        // The "cluster" writes a result; bring the case back to another local folder.
        std::fs::write(remote.join("0.5/p"), "result\n").unwrap();
        let back = root.join("back");
        std::fs::create_dir_all(&back).unwrap();
        pull(remote.to_str().unwrap(), &back, None).unwrap();
        for f in ["system/controlDict", "0.5/U", "0.5/p", "job.slurm"] {
            assert_eq!(
                std::fs::read(remote.join(f)).unwrap(),
                std::fs::read(back.join("cavity").join(f)).unwrap(),
                "{f}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// INT-24: in No network mode and in Approved hosts only mode, a command that names a host
    /// that is not allowed is refused before `scp` or `ssh` starts, and the log says so.
    #[test]
    fn test_int_24_locked_modes_refuse_hosts_before_anything_runs() {
        let app = std::env::temp_dir().join(format!("orion-int24c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&app);
        std::fs::create_dir_all(&app).unwrap();
        let case = app.join("case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        std::fs::write(app.join("settings.txt"), "Network access = No network\n").unwrap();
        let e = push(&case, "me@node1:/scratch", Some(&app)).unwrap_err();
        assert!(!e.0 && e.1.contains("No network"), "{e:?}");
        assert!(submit("node1:/scratch/case", "slurm", Some(&app)).is_err());
        assert!(pull("node1:/scratch/case", &app, Some(&app)).is_err());
        std::fs::write(
            app.join("settings.txt"),
            "Network access = Approved hosts only\n",
        )
        .unwrap();
        std::fs::write(app.join("approved-hosts.txt"), "node1\n").unwrap();
        let e = push(&case, "me@node2:/scratch", Some(&app)).unwrap_err();
        assert!(e.1.contains("node2") && e.1.contains("approved"), "{e:?}");
        // An approved host passes the gate (the copy itself then fails: there is no such host
        // here, and the answer names scp, not the policy).
        let e = push(&case, "node1:/scratch", Some(&app)).unwrap_err();
        assert!(!e.1.contains("approved list"), "{e:?}");
        let log = crate::access_log::tail(&app, 20);
        assert!(
            log.iter()
                .any(|l| l.contains("refused cluster-push host=node2")),
            "{log:?}"
        );
        assert!(
            log.iter()
                .any(|l| l.contains("allowed cluster-push host=node1")),
            "{log:?}"
        );
        assert!(
            log.iter()
                .any(|l| l.contains("refused cluster-submit host=node1")),
            "{log:?}"
        );
        let _ = std::fs::remove_dir_all(&app);
    }

    /// Files the job removed are moved beside the case, never deleted; files made locally
    /// during the run, and files the cluster has, stay.
    #[test]
    fn test_int_15_files_the_job_removed_are_set_aside() {
        let root = std::env::temp_dir().join(format!("orion-int15c-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (case, pulled) = (root.join("case"), root.join("pulled"));
        for (dir, file) in [
            (&case, "system/controlDict"),
            (&case, "processor7/0/p"),
            (&case, "100/U"),
            (&pulled, "system/controlDict"),
            (&pulled, "300/U"),
        ] {
            std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
            std::fs::write(dir.join(file), file).unwrap();
        }
        let mut sent = Vec::new();
        files_in(&case, Path::new(""), &mut sent).unwrap();
        std::fs::write(case.join("made-during-the-run"), "x").unwrap();
        let aside = free_folder(&root, "aside");
        assert_eq!(set_aside(&case, &pulled, &sent, &aside).unwrap(), 2);
        assert!(!case.join("processor7").exists() && !case.join("100").exists());
        assert!(aside.join("processor7/0/p").is_file() && aside.join("100/U").is_file());
        assert!(case.join("system/controlDict").is_file());
        assert!(case.join("made-during-the-run").is_file());
        assert_eq!(free_folder(&root, "aside"), root.join("aside-2"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_int_15_bad_inputs_are_refused_before_anything_runs() {
        let d = std::env::temp_dir().join(format!("orion-int15b-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(job(&d, "lsf", &spec()).unwrap_err().0);
        let mut bad = spec();
        bad.name = "a;b".into();
        assert!(job(&d, "pbs", &bad).unwrap_err().0);
        assert!(!job(&d, "pbs", &spec()).unwrap_err().0, "not a case folder");
        assert!(push(&d, "-oProxyCommand=x:/y", None).unwrap_err().0);
        assert!(submit("/local/folder", "slurm", None).unwrap_err().0);
        assert!(pull("host:/x", &d.join("none"), None).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
