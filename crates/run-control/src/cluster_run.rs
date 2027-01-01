//! RUN-14: a run on a Slurm or PBS cluster over SSH. This module holds what to ask the cluster
//! (as `ssh` argument lists, never a shell string built from user text) and how to read the
//! answers: the job id after a submit, the job state, and the new part of the solver log. The
//! caller runs the commands (`Transport`) and feeds the log text on to the residual reader, so
//! a remote run shows the same live residuals a local one does.

use crate::cluster::{quoted_dir, Scheduler, Target};

/// Where a submitted job is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobState {
    Pending,
    Running,
    Completed,
    /// The scheduler's word (`FAILED`, `CANCELLED`, `TIMEOUT`, `E` ...).
    Failed(String),
    /// The scheduler no longer knows the job (it is past its record time).
    Gone,
}

impl JobState {
    pub fn is_finished(&self) -> bool {
        matches!(
            self,
            JobState::Completed | JobState::Failed(_) | JobState::Gone
        )
    }
}

/// A job that was submitted to a cluster.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteRun {
    pub scheduler: Scheduler,
    pub host: String,
    /// The case folder on the host.
    pub dir: String,
    pub job_id: String,
    /// The solver's log file name (`log.simpleFoam`).
    pub log_name: String,
}

/// The remote case folder after a push of `case_name` into `to`.
pub fn remote_case(to: &Target, case_name: &str) -> Result<Target, String> {
    let host = to.host.clone().ok_or(ui_text::tr!(
        "run_control.cluster_run.running_on_a_cluster_needs_host"
    ))?;
    if case_name.is_empty() || case_name.contains(['\'', '/', '\\', ':']) || to.dir.contains('\'') {
        return Err(ui_text::tr!("run_control.cluster_run.the_case_folder_name_must_not").into());
    }
    let dir = if to.dir.ends_with('/') {
        format!("{}{case_name}", to.dir)
    } else {
        format!("{}/{case_name}", to.dir)
    };
    Ok(Target {
        host: Some(host),
        dir,
    })
}

fn ssh_prefix(host: &str, remote: String) -> Vec<String> {
    vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=15".into(),
        "--".into(),
        host.to_string(),
        remote,
    ]
}

fn job_word_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '[' | ']'))
}

/// The job id from what `sbatch` (`Submitted batch job 42`) or `qsub` (`42.server`) printed.
pub fn parse_job_id(scheduler: Scheduler, output: &str) -> Option<String> {
    let id = match scheduler {
        Scheduler::Slurm => output
            .lines()
            .find_map(|l| l.trim().strip_prefix("Submitted batch job "))
            .map(|s| s.split_whitespace().next().unwrap_or("").to_string()),
        Scheduler::Pbs => output
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_string),
    }?;
    job_word_ok(&id).then_some(id)
}

/// `ssh` arguments that ask for the job's state.
pub fn state_args(run: &RemoteRun) -> Result<Vec<String>, String> {
    if !job_word_ok(&run.job_id) {
        return Err(ui_text::tr!("run_control.cluster_run.the_job_id_has_characters_that").into());
    }
    let remote = match run.scheduler {
        Scheduler::Slurm => format!("scontrol -o show job {} 2>&1; true", run.job_id),
        Scheduler::Pbs => format!("qstat -x -f {} 2>&1; true", run.job_id),
    };
    Ok(ssh_prefix(&run.host, remote))
}

/// Whether the answer is about the job: its state, or that the scheduler no longer has it.
/// Anything else (the controller cannot be reached, the command is not there) says nothing
/// about the job, which may still be running.
pub fn answers_state(scheduler: Scheduler, output: &str) -> bool {
    let (state, unknown) = match scheduler {
        // not-ui-text: matched against scheduler output
        Scheduler::Slurm => ("JobState=", "Invalid job id"),
        // not-ui-text: matched against scheduler output
        Scheduler::Pbs => ("job_state", "Unknown Job Id"),
    };
    output.contains(state) || output.contains(unknown)
}

/// Looks in a row without an answer about the job before the run is given up.
pub const UNANSWERED_LIMIT: u32 = 60;

/// The state in the scheduler's answer.
pub fn parse_state(scheduler: Scheduler, output: &str) -> JobState {
    match scheduler {
        Scheduler::Slurm => {
            let word = output
                .split_whitespace()
                .find_map(|w| w.strip_prefix("JobState="));
            match word {
                Some("PENDING") | Some("CONFIGURING") | Some("SUSPENDED") => JobState::Pending,
                Some("RUNNING") | Some("COMPLETING") => JobState::Running,
                Some("COMPLETED") => JobState::Completed,
                Some(other) => JobState::Failed(other.to_string()),
                None => JobState::Gone,
            }
        }
        Scheduler::Pbs => {
            let field = |name: &str| {
                output.lines().find_map(|l| {
                    let (k, v) = l.split_once('=')?;
                    (k.trim() == name).then(|| v.trim().to_string())
                })
            };
            match field("job_state").as_deref() {
                Some("Q") | Some("H") | Some("W") | Some("T") => JobState::Pending,
                Some("R") | Some("E") | Some("B") => JobState::Running,
                Some("F") => match field("Exit_status").as_deref() {
                    Some("0") | None => JobState::Completed,
                    Some(code) => JobState::Failed(ui_text::tr!(
                        "run_control.cluster_run.exit_status",
                        code = code
                    )),
                },
                Some(other) => JobState::Failed(other.to_string()),
                None => JobState::Gone,
            }
        }
    }
}

/// `ssh` arguments that print the solver log from byte `offset` on.
pub fn tail_args(run: &RemoteRun, offset: u64) -> Result<Vec<String>, String> {
    if run.dir.contains('\'') || run.log_name.contains(['\'', '/', ' ']) {
        return Err(ui_text::tr!("run_control.cluster_run.the_case_folder_and_the_log").into());
    }
    Ok(ssh_prefix(
        &run.host,
        format!(
            // not-ui-text: remote shell command
            "cd {} || exit 3; tail -c +{} '{}' 2>/dev/null; true",
            quoted_dir(&run.dir),
            offset + 1,
            run.log_name
        ),
    ))
}

/// `ssh` arguments that cancel the job.
pub fn cancel_args(run: &RemoteRun) -> Result<Vec<String>, String> {
    if !job_word_ok(&run.job_id) {
        return Err(
            ui_text::tr!("run_control.cluster_run.the_job_id_has_characters_that_2").into(),
        );
    }
    let tool = match run.scheduler {
        Scheduler::Slurm => "scancel",
        Scheduler::Pbs => "qdel",
    };
    Ok(ssh_prefix(&run.host, format!("{tool} {}", run.job_id)))
}

/// Runs one command on the host and returns what it printed. A real run uses `ssh`; a test may
/// answer from a script.
pub trait Transport {
    fn ssh(&self, args: &[String]) -> Result<String, String>;
}

/// What one look at the cluster found.
#[derive(Debug, PartialEq)]
pub struct Poll {
    pub state: JobState,
    /// Log text that is new since the last look.
    pub new_log: String,
}

/// Follows one job: the bytes of the log already taken and the last state.
pub struct Follower {
    pub run: RemoteRun,
    taken: u64,
    last: JobState,
    unanswered: u32,
}

impl Follower {
    pub fn new(run: RemoteRun) -> Follower {
        Follower {
            run,
            taken: 0,
            last: JobState::Pending,
            unanswered: 0,
        }
    }

    /// The job this follower watches.
    pub fn run(&self) -> &RemoteRun {
        &self.run
    }

    pub fn bytes_taken(&self) -> u64 {
        self.taken
    }

    /// One look: the state, then the new log text. Log text is read after the state, so the
    /// last look of a finished job holds the whole log. Only whole lines are returned; a
    /// part-written line waits for the next look (unless the job has finished).
    pub fn poll(&mut self, t: &dyn Transport) -> Result<Poll, String> {
        let state_text = t.ssh(&state_args(&self.run)?)?;
        let mut state = parse_state(self.run.scheduler, &state_text);
        if !answers_state(self.run.scheduler, &state_text) {
            self.unanswered += 1;
            if self.unanswered >= UNANSWERED_LIMIT {
                return Err(ui_text::tr!(
                    "run_control.cluster_run.the_scheduler_gave_no_answer_about",
                    job_id = self.run.job_id
                ));
            }
            state = self.last.clone();
        } else {
            self.unanswered = 0;
        }
        if state == JobState::Gone && self.last == JobState::Pending {
            // Not known yet (a submit that has not shown up): keep waiting.
            state = JobState::Pending;
        }
        let raw = t.ssh(&tail_args(&self.run, self.taken)?)?;
        let finished = state.is_finished();
        let usable = if finished {
            raw.len()
        } else {
            raw.rfind('\n').map_or(0, |i| i + 1)
        };
        let new_log = raw[..usable].to_string();
        self.taken += new_log.len() as u64;
        self.last = state.clone();
        Ok(Poll { state, new_log })
    }
}

/// The real transport: the `ssh` program, one argument per value.
pub struct SshTransport;

impl Transport for SshTransport {
    fn ssh(&self, args: &[String]) -> Result<String, String> {
        let out = std::process::Command::new("ssh")
            .args(args)
            .output()
            .map_err(|e| {
                ui_text::tr!(
                    "run_control.cluster_run.ssh_could_not_start_install_it",
                    e = e
                )
            })?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
        let text = String::from_utf8_lossy(&out.stderr);
        Err(ui_text::tr!(
            "run_control.cluster_run.ssh_failed_check_the_host_name",
            tr = text
                .lines()
                .next()
                .unwrap_or(ui_text::tr!("run_control.cluster_run.no_message"))
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(s: Scheduler) -> RemoteRun {
        RemoteRun {
            scheduler: s,
            host: "me@node1".into(),
            dir: "/scratch/cavity".into(),
            job_id: "42".into(),
            log_name: "log.icoFoam".into(),
        }
    }

    #[test]
    fn test_run_14_job_ids_and_states_are_read_from_scheduler_text() {
        assert_eq!(
            parse_job_id(Scheduler::Slurm, "Submitted batch job 42\n").as_deref(),
            Some("42")
        );
        assert_eq!(
            parse_job_id(Scheduler::Pbs, "7.pbsserver\n").as_deref(),
            Some("7.pbsserver")
        );
        assert_eq!(parse_job_id(Scheduler::Slurm, "sbatch: error\n"), None);
        assert_eq!(parse_job_id(Scheduler::Pbs, "; rm -rf /\n"), None);
        let slurm = |s: &str| {
            parse_state(
                Scheduler::Slurm,
                &format!("JobId=42 JobState={s} Reason=None"),
            )
        };
        assert_eq!(slurm("PENDING"), JobState::Pending);
        assert_eq!(slurm("RUNNING"), JobState::Running);
        assert_eq!(slurm("COMPLETED"), JobState::Completed);
        assert_eq!(slurm("TIMEOUT"), JobState::Failed("TIMEOUT".into()));
        assert_eq!(
            parse_state(Scheduler::Slurm, "slurm_load_jobs error: Invalid job id"),
            JobState::Gone
        );
        let pbs = |s: &str| {
            parse_state(
                Scheduler::Pbs,
                &format!("Job Id: 7\n    job_state = {s}\n    Exit_status = 0\n"),
            )
        };
        assert_eq!(pbs("R"), JobState::Running);
        assert_eq!(pbs("F"), JobState::Completed);
        assert_eq!(
            parse_state(Scheduler::Pbs, "job_state = F\nExit_status = 271\n"),
            JobState::Failed("exit status 271".into())
        );
    }

    #[test]
    fn test_run_14_commands_are_separate_arguments_and_refuse_odd_values() {
        let a = state_args(&run(Scheduler::Slurm)).unwrap();
        assert_eq!(a[4], "--");
        assert_eq!(a[5], "me@node1");
        assert_eq!(a[6], "scontrol -o show job 42 2>&1; true");
        let t = tail_args(&run(Scheduler::Slurm), 10).unwrap();
        assert_eq!(
            t[6],
            "cd '/scratch/cavity' || exit 3; tail -c +11 'log.icoFoam' 2>/dev/null; true"
        );
        let mut bad = run(Scheduler::Slurm);
        bad.job_id = "42; rm -rf ~".into();
        assert!(state_args(&bad).is_err() && cancel_args(&bad).is_err());
        let mut bad = run(Scheduler::Slurm);
        bad.dir = "/a'b".into();
        assert!(tail_args(&bad, 0).is_err());
        let to = Target::parse("me@node1:/scratch").unwrap();
        assert_eq!(remote_case(&to, "cavity").unwrap().dir, "/scratch/cavity");
        assert!(remote_case(&to, "a'b").is_err());
        assert!(remote_case(&Target::parse("/tmp/x").unwrap(), "c").is_err());
    }

    /// Answers like a cluster would: the state moves on at each look, the log grows by whole
    /// and part lines.
    struct Script {
        states: RefCell<Vec<&'static str>>,
        logs: RefCell<Vec<String>>,
    }
    impl Transport for Script {
        fn ssh(&self, args: &[String]) -> Result<String, String> {
            if args[6].starts_with("scontrol") {
                let mut s = self.states.borrow_mut();
                let w = if s.len() > 1 { s.remove(0) } else { s[0] };
                Ok(format!("JobId=42 JobState={w}"))
            } else {
                let full = self.logs.borrow().last().unwrap().clone();
                let from: usize = args[6]
                    .split("tail -c +")
                    .nth(1)
                    .unwrap()
                    .split(' ')
                    .next()
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
                    - 1;
                Ok(full.get(from..).unwrap_or("").to_string())
            }
        }
    }

    #[test]
    fn test_run_14_follower_returns_each_log_line_once_and_only_whole_lines() {
        let t = Script {
            states: RefCell::new(vec!["PENDING", "RUNNING", "RUNNING", "COMPLETED"]),
            logs: RefCell::new(vec!["Time = 1\nUx 1\nTime = 2\nUx 2".into()]),
        };
        let mut f = Follower::new(run(Scheduler::Slurm));
        let a = f.poll(&t).unwrap();
        assert_eq!(a.state, JobState::Pending);
        assert_eq!(a.new_log, "Time = 1\nUx 1\nTime = 2\n");
        let b = f.poll(&t).unwrap();
        assert_eq!(b.state, JobState::Running);
        assert_eq!(b.new_log, "");
        t.logs
            .borrow_mut()
            .push("Time = 1\nUx 1\nTime = 2\nUx 2\nEnd\n".into());
        let c = f.poll(&t).unwrap();
        assert_eq!(c.new_log, "Ux 2\nEnd\n");
        let d = f.poll(&t).unwrap();
        assert_eq!(d.state, JobState::Completed);
        assert_eq!(d.new_log, "");
        assert_eq!(f.bytes_taken(), 32);
    }

    /// A scheduler that cannot be reached says nothing about the job: it is not finished.
    #[test]
    fn test_int_15_an_unreachable_scheduler_does_not_finish_the_job() {
        struct Down(RefCell<u32>);
        impl Transport for Down {
            fn ssh(&self, args: &[String]) -> Result<String, String> {
                if !args[6].starts_with("scontrol") {
                    return Ok(String::new());
                }
                let mut n = self.0.borrow_mut();
                *n += 1;
                Ok(if *n == 1 {
                    "JobId=42 JobState=RUNNING".into()
                } else {
                    "slurm_load_jobs error: Unable to contact slurm controller".into()
                })
            }
        }
        let t = Down(RefCell::new(0));
        let mut f = Follower::new(run(Scheduler::Slurm));
        for _ in 0..UNANSWERED_LIMIT {
            assert_eq!(f.poll(&t).unwrap().state, JobState::Running);
        }
        assert!(f.poll(&t).unwrap_err().contains("may still be running"));
        assert!(answers_state(
            Scheduler::Pbs,
            "qstat: Unknown Job Id 7.server"
        ));
        assert!(!answers_state(Scheduler::Pbs, "Connection refused"));
    }

    #[test]
    fn test_int_15_a_home_folder_is_read_by_the_cluster_shell() {
        let mut r = run(Scheduler::Slurm);
        r.dir = "~/cases/cavity".into();
        assert!(tail_args(&r, 0).unwrap()[6].starts_with("cd ~/'cases/cavity' ||"));
        let to = Target::parse("node1:~/cases").unwrap();
        assert_eq!(
            crate::cluster::make_dir_args(&to).unwrap()[4],
            "mkdir -p -- ~/'cases'"
        );
    }

    #[test]
    fn test_run_14_a_finished_job_returns_a_log_that_ends_without_a_newline() {
        let t = Script {
            states: RefCell::new(vec!["COMPLETED"]),
            logs: RefCell::new(vec!["Time = 1\nEnd".into()]),
        };
        let mut f = Follower::new(run(Scheduler::Slurm));
        let a = f.poll(&t).unwrap();
        assert_eq!(a.new_log, "Time = 1\nEnd");
    }
}
