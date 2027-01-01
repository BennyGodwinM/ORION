//! INT-15: HPC clusters. Job scripts for Slurm and PBS, and the copy of a case to the cluster
//! and back, as argument lists for `scp` and `ssh` (no shell string is built from a path or a
//! user's text: every value is checked against a short list of allowed characters, and every
//! command is separate arguments).
//!
//! The scripts decompose the case, run the solver under `mpirun`, and reconstruct the result,
//! the same stages a local parallel run goes through.

/// The scheduler a script is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheduler {
    Slurm,
    Pbs,
}

impl Scheduler {
    pub fn parse(s: &str) -> Option<Scheduler> {
        match s.to_ascii_lowercase().as_str() {
            "slurm" => Some(Scheduler::Slurm),
            "pbs" => Some(Scheduler::Pbs),
            _ => None,
        }
    }

    /// The command that submits a script.
    pub fn submit_command(self) -> &'static str {
        match self {
            Scheduler::Slurm => "sbatch",
            Scheduler::Pbs => "qsub",
        }
    }

    /// The script's file name.
    pub fn script_name(self) -> &'static str {
        match self {
            Scheduler::Slurm => "job.slurm",
            Scheduler::Pbs => "job.pbs",
        }
    }
}

/// What a job needs.
#[derive(Clone, Debug, PartialEq)]
pub struct JobSpec {
    pub name: String,
    /// MPI ranks in all.
    pub ranks: u32,
    /// Nodes the ranks are spread over (the ranks must divide evenly).
    pub nodes: u32,
    /// `HH:MM:SS`.
    pub wall_time: String,
    pub queue: Option<String>,
    pub account: Option<String>,
    /// The solver application (`simpleFoam`).
    pub solver: String,
    /// The OpenFOAM `etc/bashrc` on the cluster.
    pub bashrc: String,
}

fn word_ok(s: &str, allowed_extra: &[char]) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || allowed_extra.contains(&c))
}

/// `Ok` when every value can be written into a script, else the problem and the fix.
pub fn check(spec: &JobSpec) -> Result<(), String> {
    if !word_ok(&spec.name, &['_', '-', '.']) {
        return Err(ui_text::tr!("run_control.cluster.the_job_name_may_use_letters").into());
    }
    if spec.ranks == 0 || spec.ranks > 100_000 {
        return Err(ui_text::tr!("run_control.cluster.the_number_of_ranks_must_be").into());
    }
    if spec.nodes == 0 || spec.nodes > spec.ranks || !spec.ranks.is_multiple_of(spec.nodes) {
        return Err(ui_text::tr!(
            "run_control.cluster.ranks_cannot_be_spread_evenly_over",
            ranks = spec.ranks,
            nodes = spec.nodes
        ));
    }
    let wall_ok = {
        let p: Vec<&str> = spec.wall_time.split(':').collect();
        p.len() == 3
            && p[0].len() <= 4
            && !p[0].is_empty()
            && p[0].bytes().all(|b| b.is_ascii_digit())
            && p[1..].iter().all(|x| {
                x.len() == 2
                    && x.bytes().all(|b| b.is_ascii_digit())
                    && x.parse::<u8>().is_ok_and(|v| v < 60)
            })
    };
    if !wall_ok {
        return Err(ui_text::tr!("run_control.cluster.the_wall_time_must_be_hh").into());
    }
    for (what, v) in [("queue", &spec.queue), ("account", &spec.account)] {
        if let Some(v) = v {
            if !word_ok(v, &['_', '-', '.']) {
                return Err(ui_text::tr!(
                    "run_control.cluster.the_may_use_letters_digits_underscore",
                    what = what
                ));
            }
        }
    }
    if !word_ok(&spec.solver, &['_']) {
        return Err(ui_text::tr!("run_control.cluster.the_solver_name_may_use_letters").into());
    }
    if !word_ok(&spec.bashrc, &['_', '-', '.', '/', '~']) {
        return Err(ui_text::tr!("run_control.cluster.the_openfoam_bashrc_path_may_use").into());
    }
    Ok(())
}

/// The job script text.
pub fn script(scheduler: Scheduler, spec: &JobSpec) -> Result<String, String> {
    check(spec)?;
    let mut s = String::from("#!/bin/bash\n");
    match scheduler {
        Scheduler::Slurm => {
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#SBATCH --job-name={}\n", spec.name));
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#SBATCH --nodes={}\n", spec.nodes));
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#SBATCH --ntasks={}\n", spec.ranks));
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#SBATCH --time={}\n", spec.wall_time));
            if let Some(q) = &spec.queue {
                // not-ui-text: Slurm/PBS script text
                s.push_str(&format!("#SBATCH --partition={q}\n"));
            }
            if let Some(a) = &spec.account {
                // not-ui-text: Slurm/PBS script text
                s.push_str(&format!("#SBATCH --account={a}\n"));
            }
            // not-ui-text: Slurm/PBS script text
            s.push_str("#SBATCH --output=log.slurm.%j\n");
        }
        Scheduler::Pbs => {
            let per = spec.ranks / spec.nodes;
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#PBS -N {}\n", spec.name));
            s.push_str(&format!(
                // not-ui-text: Slurm/PBS script text
                "#PBS -l select={}:ncpus={per}:mpiprocs={per}\n",
                spec.nodes
            ));
            // not-ui-text: Slurm/PBS script text
            s.push_str(&format!("#PBS -l walltime={}\n", spec.wall_time));
            if let Some(q) = &spec.queue {
                // not-ui-text: Slurm/PBS script text
                s.push_str(&format!("#PBS -q {q}\n"));
            }
            if let Some(a) = &spec.account {
                // not-ui-text: Slurm/PBS script text
                s.push_str(&format!("#PBS -A {a}\n"));
            }
            // not-ui-text: Slurm/PBS script text
            s.push_str("#PBS -j oe\n#PBS -o log.pbs\n");
        }
    }
    // OpenFOAM's bashrc is not safe under `set -e` (it runs commands that may fail), so it is
    // sourced first.
    // not-ui-text: Slurm/PBS script text
    s.push_str("# Written by ORION. Run from the case folder.\n");
    // not-ui-text: Slurm/PBS script text
    s.push_str(&format!("source {}\n", spec.bashrc));
    // not-ui-text: Slurm/PBS script text
    s.push_str("set -e\n");
    s.push_str(match scheduler {
        // not-ui-text: Slurm/PBS script text
        Scheduler::Slurm => "cd \"$SLURM_SUBMIT_DIR\"\n",
        // not-ui-text: Slurm/PBS script text
        Scheduler::Pbs => "cd \"$PBS_O_WORKDIR\"\n",
    });
    if spec.ranks > 1 {
        s.push_str(&format!(
            // not-ui-text: Slurm/PBS script text
            "# The case's system/decomposeParDict must name {} subdomains.\n",
            spec.ranks
        ));
        s.push_str("decomposePar -force > log.decomposePar 2>&1\n");
        s.push_str(&format!(
            "mpirun -np {} {} -parallel > log.{} 2>&1\n",
            spec.ranks, spec.solver, spec.solver
        ));
        s.push_str("reconstructPar -latestTime > log.reconstructPar 2>&1\n");
    } else {
        s.push_str(&format!("{} > log.{} 2>&1\n", spec.solver, spec.solver));
    }
    Ok(s)
}

/// A place on a cluster: `user@host:/path` or `host:path`, or a local folder (for a test).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// `None` for a local folder.
    pub host: Option<String>,
    pub dir: String,
}

impl Target {
    pub fn parse(text: &str) -> Result<Target, String> {
        let bad = || ui_text::tr!("run_control.cluster.the_cluster_place_must_be_host").to_string();
        if text.starts_with('-') || text.is_empty() {
            return Err(bad());
        }
        match text.split_once(':') {
            Some((host, dir)) => {
                if !word_ok(host, &['_', '-', '.', '@'])
                    || !word_ok(dir, &['_', '-', '.', '/', '~'])
                {
                    return Err(bad());
                }
                Ok(Target {
                    host: Some(host.to_string()),
                    dir: dir.to_string(),
                })
            }
            None => {
                // A local folder path (an absolute path or a name), used by tests and by a
                // cluster that mounts the same disk.
                if text.contains(['\n', '\r', '\0']) {
                    return Err(bad());
                }
                Ok(Target {
                    host: None,
                    dir: text.to_string(),
                })
            }
        }
    }

    /// The text `scp` takes for this place.
    pub fn scp_text(&self) -> String {
        match &self.host {
            Some(h) => format!("{h}:{}", self.dir),
            None => self.dir.clone(),
        }
    }
}

/// The `scp` arguments that copy the case folder `case` into the folder `to` (the case's own
/// folder name is kept), keeping times.
pub fn push_args(case: &std::path::Path, to: &Target) -> Vec<std::ffi::OsString> {
    ["-r", "-p", "-q", "--"]
        .iter()
        .map(std::ffi::OsString::from)
        .chain([case.as_os_str().to_os_string(), to.scp_text().into()])
        .collect()
}

/// The `scp` arguments that copy the remote case folder `from` into the local folder `into`.
pub fn pull_args(from: &Target, into: &std::path::Path) -> Vec<std::ffi::OsString> {
    ["-r", "-p", "-q", "--"]
        .iter()
        .map(std::ffi::OsString::from)
        .chain([from.scp_text().into(), into.as_os_str().to_os_string()])
        .collect()
}

/// A checked folder as one word of a remote command. A leading `~/` stays outside the quotes,
/// so the cluster's shell reads it as the home folder, as `scp` does.
pub fn quoted_dir(dir: &str) -> String {
    match dir.strip_prefix("~/") {
        Some(rest) => format!("~/'{rest}'"),
        None if dir == "~" => "~".to_string(),
        None => format!("'{dir}'"),
    }
}

/// The `ssh` arguments that make the folder `to` on the cluster. Without it, `scp -r` into a
/// folder that is not there yet makes that folder the case itself. `None` for a local folder.
pub fn make_dir_args(to: &Target) -> Option<Vec<String>> {
    let host = to.host.clone()?;
    Some(vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "--".into(),
        host,
        // not-ui-text: remote shell command
        format!("mkdir -p -- {}", quoted_dir(&to.dir)),
    ])
}

/// The `ssh` arguments that submit the job script in the remote case folder. The remote
/// command is one string by the nature of `ssh`; both parts are checked words and the folder
/// is single-quoted.
pub fn submit_args(scheduler: Scheduler, case_dir: &Target) -> Result<Vec<String>, String> {
    let host = case_dir.host.clone().ok_or(ui_text::tr!(
        "run_control.cluster.submitting_needs_host_folder_not_a"
    ))?;
    if case_dir.dir.contains('\'') {
        return Err(ui_text::tr!("run_control.cluster.the_folder_must_not_contain_a").into());
    }
    Ok(vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "--".into(),
        host,
        format!(
            // not-ui-text: remote shell command
            "cd {} && {} {}",
            quoted_dir(&case_dir.dir),
            scheduler.submit_command(),
            scheduler.script_name()
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> JobSpec {
        JobSpec {
            name: "wing_alpha4".into(),
            ranks: 16,
            nodes: 2,
            wall_time: "04:30:00".into(),
            queue: Some("normal".into()),
            account: Some("proj-17".into()),
            solver: "simpleFoam".into(),
            bashrc: "/opt/openfoam2406/etc/bashrc".into(),
        }
    }

    #[test]
    fn test_int_15_slurm_script_has_the_directives_and_the_three_stages() {
        let s = script(Scheduler::Slurm, &spec()).unwrap();
        for want in [
            "#SBATCH --job-name=wing_alpha4",
            "#SBATCH --nodes=2",
            "#SBATCH --ntasks=16",
            "#SBATCH --time=04:30:00",
            "#SBATCH --partition=normal",
            "#SBATCH --account=proj-17",
            "source /opt/openfoam2406/etc/bashrc",
            "cd \"$SLURM_SUBMIT_DIR\"",
            "decomposePar -force",
            "mpirun -np 16 simpleFoam -parallel",
            "reconstructPar -latestTime",
        ] {
            assert!(s.contains(want), "{want}\n{s}");
        }
        assert!(s.starts_with("#!/bin/bash\n"));
    }

    #[test]
    fn test_int_15_pbs_script_spreads_ranks_over_nodes() {
        let s = script(Scheduler::Pbs, &spec()).unwrap();
        assert!(s.contains("#PBS -N wing_alpha4"));
        assert!(s.contains("#PBS -l select=2:ncpus=8:mpiprocs=8"));
        assert!(s.contains("#PBS -l walltime=04:30:00"));
        assert!(s.contains("#PBS -q normal") && s.contains("#PBS -A proj-17"));
        assert!(s.contains("cd \"$PBS_O_WORKDIR\""));
        let mut one = spec();
        one.ranks = 1;
        one.nodes = 1;
        let s = script(Scheduler::Slurm, &one).unwrap();
        assert!(!s.contains("mpirun") && s.contains("simpleFoam > log.simpleFoam"));
    }

    #[test]
    fn test_int_15_values_that_could_inject_commands_are_refused() {
        for (field, value) in [
            ("name", "a;rm -rf ~"),
            ("name", "-x"),
            ("queue", "q$(id)"),
            ("solver", "simpleFoam && id"),
            ("bashrc", "/x y/bashrc"),
            ("bashrc", "/x/`id`"),
            ("wall", "4h"),
            ("wall", "04:99:00"),
        ] {
            let mut s = spec();
            match field {
                "name" => s.name = value.into(),
                "queue" => s.queue = Some(value.into()),
                "solver" => s.solver = value.into(),
                "bashrc" => s.bashrc = value.into(),
                _ => s.wall_time = value.into(),
            }
            assert!(script(Scheduler::Slurm, &s).is_err(), "{field} {value}");
        }
        let mut s = spec();
        s.nodes = 3;
        assert!(check(&s).unwrap_err().contains("divides the ranks"));
        assert!(Target::parse("host:/a;b").is_err());
        assert!(Target::parse("-oProxyCommand=x:/a").is_err());
        assert!(Target::parse("me@node.example:/scratch/me/case").is_ok());
        assert!(
            submit_args(Scheduler::Slurm, &Target::parse("/tmp/x").unwrap())
                .unwrap_err()
                .contains("HOST:FOLDER")
        );
    }

    #[test]
    fn test_int_15_submit_and_copy_arguments_are_separate_and_end_options() {
        let t = Target::parse("me@node:/scratch/c").unwrap();
        let a = submit_args(Scheduler::Pbs, &t).unwrap();
        assert_eq!(a[2], "--");
        assert_eq!(a[3], "me@node");
        assert_eq!(a[4], "cd '/scratch/c' && qsub job.pbs");
        let p = push_args(std::path::Path::new("/w/case"), &t);
        assert_eq!(p[3], "--");
        assert_eq!(p[5], "me@node:/scratch/c");
    }
}
